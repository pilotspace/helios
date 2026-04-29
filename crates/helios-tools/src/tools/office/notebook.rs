//! `NbReadTool` — Jupyter Notebook reader + cell-granular diff.
//!
//! Parses `.ipynb` (Jupyter Notebook format 4) JSON into a typed `Notebook`
//! struct. `NbDiff` computes cell-granular diff (add / delete / modify per
//! cell index).
//!
//! Pyodide cell execution is out of scope for Phase 18 (deferred to v1.1
//! sidecar daemon).
//!
//! Size limit: 5 MB.

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::size_guard::{self, OfficeFormat};
use crate::path::resolve_under;

// ---------------------------------------------------------------------------
// Notebook types
// ---------------------------------------------------------------------------

/// Jupyter cell type discriminant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellType {
    /// Python (or other language) code cell.
    Code,
    /// Markdown cell.
    Markdown,
    /// Raw cell (no transformation).
    Raw,
}

/// A single Jupyter notebook cell.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NotebookCell {
    /// Cell type.
    pub cell_type: CellType,
    /// Source lines joined into a single string.
    pub source: String,
    /// Cell outputs (code cells only; empty for markdown/raw).
    pub outputs: Vec<CellOutput>,
    /// Execution count (code cells only; `None` if not executed).
    pub execution_count: Option<u32>,
    /// Cell metadata (passed through as-is).
    pub metadata: Value,
}

/// A single output entry from a code cell.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CellOutput {
    /// Output type: `"stream"`, `"execute_result"`, `"display_data"`, `"error"`.
    pub output_type: String,
    /// Text content (for stream / `execute_result` outputs).
    pub text: Option<String>,
}

/// Parsed Jupyter notebook.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notebook {
    /// Notebook format major version.
    pub nbformat: u32,
    /// Notebook format minor version.
    pub nbformat_minor: u32,
    /// Ordered list of cells.
    pub cells: Vec<NotebookCell>,
    /// Kernel info and other metadata.
    pub metadata: Value,
}

// ---------------------------------------------------------------------------
// Diff types
// ---------------------------------------------------------------------------

/// A cell-granular diff entry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CellDiffOp {
    /// A cell was added in the new notebook.
    Add {
        /// 0-based index in the new notebook.
        index: usize,
        /// The new cell.
        cell: NotebookCell,
    },
    /// A cell was deleted from the old notebook.
    Delete {
        /// 0-based index in the old notebook.
        index: usize,
        /// The deleted cell.
        cell: NotebookCell,
    },
    /// A cell was modified.
    Modify {
        /// 0-based index (same in both old and new).
        index: usize,
        /// Old version.
        old: NotebookCell,
        /// New version.
        new: NotebookCell,
    },
}

/// Compute a cell-granular diff between two notebooks.
///
/// Uses a simple position-wise comparison (no LCS). For Phase 18 this is
/// sufficient; a proper Myers diff is deferred to v1.2.
#[must_use]
pub fn nb_diff(old: &Notebook, new: &Notebook) -> Vec<CellDiffOp> {
    let mut ops = Vec::new();
    let old_len = old.cells.len();
    let new_len = new.cells.len();
    let common = old_len.min(new_len);

    // Position-wise comparison for cells that exist in both.
    for i in 0..common {
        if old.cells[i] != new.cells[i] {
            ops.push(CellDiffOp::Modify {
                index: i,
                old: old.cells[i].clone(),
                new: new.cells[i].clone(),
            });
        }
    }

    // Extra cells in old → Delete.
    for i in common..old_len {
        ops.push(CellDiffOp::Delete {
            index: i,
            cell: old.cells[i].clone(),
        });
    }

    // Extra cells in new → Add.
    for i in common..new_len {
        ops.push(CellDiffOp::Add {
            index: i,
            cell: new.cells[i].clone(),
        });
    }

    ops
}

// ---------------------------------------------------------------------------
// Parse
// ---------------------------------------------------------------------------

/// Parse raw `.ipynb` JSON bytes into a `Notebook`. Sync.
///
/// # Errors
///
/// Returns `HeliosError::Tool(ToolError::MemoryError(_))` if the bytes are
/// not valid JSON or if required fields (`nbformat`, `cells`) are missing or
/// have an unexpected type.
pub fn parse_notebook(bytes: &[u8]) -> HeliosResult<Notebook> {
    let raw: Value = serde_json::from_slice(bytes)
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("ipynb JSON: {e}"))))?;

    let nbformat = u32::try_from(
        raw["nbformat"]
            .as_u64()
            .ok_or_else(|| HeliosError::Tool(ToolError::MemoryError("missing nbformat".into())))?,
    )
    .unwrap_or(4);
    let nbformat_minor = u32::try_from(raw["nbformat_minor"].as_u64().unwrap_or(0)).unwrap_or(0);
    let metadata = raw["metadata"].clone();

    let raw_cells = raw["cells"]
        .as_array()
        .ok_or_else(|| HeliosError::Tool(ToolError::MemoryError("missing cells array".into())))?;

    let cells = raw_cells
        .iter()
        .map(parse_cell)
        .collect::<HeliosResult<Vec<_>>>()?;

    Ok(Notebook {
        nbformat,
        nbformat_minor,
        cells,
        metadata,
    })
}

fn parse_cell(raw: &Value) -> HeliosResult<NotebookCell> {
    let cell_type_str = raw["cell_type"].as_str().ok_or_else(|| {
        HeliosError::Tool(ToolError::MemoryError("cell missing cell_type".into()))
    })?;

    let cell_type = match cell_type_str {
        "code" => CellType::Code,
        "markdown" => CellType::Markdown,
        "raw" => CellType::Raw,
        other => {
            return Err(HeliosError::Tool(ToolError::MemoryError(format!(
                "unknown cell_type: {other}"
            ))));
        },
    };

    // Source can be a string or an array of strings.
    let source = match &raw["source"] {
        Value::String(s) => s.clone(),
        Value::Array(lines) => lines
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    };

    let execution_count = raw["execution_count"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok());
    let metadata = raw["metadata"].clone();

    let outputs = if let Some(arr) = raw["outputs"].as_array() {
        arr.iter().map(parse_output).collect()
    } else {
        Vec::new()
    };

    Ok(NotebookCell {
        cell_type,
        source,
        outputs,
        execution_count,
        metadata,
    })
}

fn parse_output(raw: &Value) -> CellOutput {
    let output_type = raw["output_type"].as_str().unwrap_or("unknown").to_string();

    let text = match &raw["text"] {
        Value::String(s) => Some(s.clone()),
        Value::Array(lines) => Some(
            lines
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(""),
        ),
        _ => None,
    };

    CellOutput { output_type, text }
}

// ---------------------------------------------------------------------------
// Schema and Tool impl
// ---------------------------------------------------------------------------

const SCHEMA_NB_READ: &str = r#"{
  "type": "object",
  "required": ["path"],
  "properties": {
    "path": { "type": "string", "description": "Path to the .ipynb notebook file." },
    "diff_path": {
      "type": "string",
      "description": "Optional path to a second .ipynb file to diff against. If provided, the response includes a cell-granular diff."
    }
  },
  "additionalProperties": false
}"#;

#[derive(Deserialize)]
struct ReadInput {
    path: String,
    diff_path: Option<String>,
}

/// Jupyter notebook reader + cell-diff tool.
pub struct NbReadTool;

#[async_trait]
impl Tool for NbReadTool {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "NbRead"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "NbRead".into(),
            description: "Parse a .ipynb notebook into a typed cell tree. Optionally diff against a second notebook. Size limit: 5 MB.".into(),
            input_schema: serde_json::from_str(SCHEMA_NB_READ)
                .expect("SCHEMA_NB_READ must be valid JSON"),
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

        let finished = match nb_read_body(input, &ctx).await {
            Ok(output) => ToolEvent::Finished {
                call_id,
                result: ToolResult {
                    call_id,
                    is_error: false,
                    output,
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

async fn nb_read_body(input: Value, ctx: &ToolCtx) -> HeliosResult<Value> {
    let args: ReadInput = serde_json::from_value(input).map_err(|e| {
        HeliosError::Tool(ToolError::SchemaInvalid {
            detail: e.to_string(),
        })
    })?;

    let resolved = resolve_under(&ctx.cwd, &args.path).await?;
    size_guard::check(&resolved, OfficeFormat::Ipynb).await?;

    let bytes = tokio::fs::read(&resolved)
        .await
        .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;

    let notebook = tokio::task::spawn_blocking(move || parse_notebook(&bytes))
        .await
        .map_err(|e| HeliosError::Tool(ToolError::MemoryError(format!("spawn_blocking: {e}"))))??;

    if let Some(diff_path_str) = args.diff_path {
        let resolved_diff = resolve_under(&ctx.cwd, &diff_path_str).await?;
        size_guard::check(&resolved_diff, OfficeFormat::Ipynb).await?;

        let diff_bytes = tokio::fs::read(&resolved_diff)
            .await
            .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;

        let notebook_clone = notebook.clone();
        let diff_notebook = tokio::task::spawn_blocking(move || parse_notebook(&diff_bytes))
            .await
            .map_err(|e| {
                HeliosError::Tool(ToolError::MemoryError(format!("spawn_blocking: {e}")))
            })??;

        let diff = nb_diff(&notebook_clone, &diff_notebook);
        Ok(serde_json::json!({
            "notebook": notebook_clone,
            "diff": diff,
        }))
    } else {
        Ok(serde_json::json!({ "notebook": notebook }))
    }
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

    const MINIMAL_NOTEBOOK: &str = concat!(
        "{",
        r#""nbformat": 4,"#,
        r#""nbformat_minor": 5,"#,
        r#""metadata": {"kernelspec": {"name": "python3", "display_name": "Python 3"}},"#,
        r#""cells": ["#,
        r#"{"cell_type": "code", "source": ["print('hello')\n", "x = 1\n"], "outputs": [{"output_type": "stream", "text": ["hello\n"]}], "execution_count": 1, "metadata": {}},"#,
        r#"{"cell_type": "markdown", "source": ["Hello markdown\n"], "outputs": [], "execution_count": null, "metadata": {}}"#,
        "]}"
    );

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
        let mut stream = NbReadTool.run(input, ctx).await.expect("run ok");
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
    async fn nb_reader_parses_code_and_markdown_cells() {
        let (_tmp, ctx) = temp_ctx().await;
        let nb_path = ctx.cwd.join("test.ipynb");
        tokio::fs::write(&nb_path, MINIMAL_NOTEBOOK)
            .await
            .expect("write");

        let result = run_read(serde_json::json!({ "path": "test.ipynb" }), ctx).await;
        assert!(!result.is_error, "parse failed: {}", result.output);

        let nb: Notebook =
            serde_json::from_value(result.output["notebook"].clone()).expect("parse notebook");
        assert_eq!(nb.nbformat, 4);
        assert_eq!(nb.cells.len(), 2, "must have 2 cells");
        assert_eq!(nb.cells[0].cell_type, CellType::Code);
        assert_eq!(nb.cells[1].cell_type, CellType::Markdown);
        assert!(
            nb.cells[0].source.contains("print"),
            "code source preserved"
        );
    }

    #[tokio::test]
    async fn nb_reader_preserves_output_fields() {
        let (_tmp, ctx) = temp_ctx().await;
        let nb_path = ctx.cwd.join("output.ipynb");
        tokio::fs::write(&nb_path, MINIMAL_NOTEBOOK)
            .await
            .expect("write");

        let result = run_read(serde_json::json!({ "path": "output.ipynb" }), ctx).await;
        assert!(!result.is_error, "parse failed: {}", result.output);

        let nb: Notebook =
            serde_json::from_value(result.output["notebook"].clone()).expect("parse notebook");
        let code_cell = &nb.cells[0];
        assert_eq!(code_cell.execution_count, Some(1));
        assert_eq!(code_cell.outputs.len(), 1);
        assert_eq!(code_cell.outputs[0].output_type, "stream");
        assert!(
            code_cell.outputs[0]
                .text
                .as_deref()
                .map_or(false, |t| t.contains("hello")),
            "output text preserved"
        );
    }

    #[test]
    fn nb_diff_detects_cell_modification() {
        let old = Notebook {
            nbformat: 4,
            nbformat_minor: 5,
            cells: vec![
                NotebookCell {
                    cell_type: CellType::Code,
                    source: "x = 1".into(),
                    outputs: vec![],
                    execution_count: Some(1),
                    metadata: Value::Null,
                },
                NotebookCell {
                    cell_type: CellType::Markdown,
                    source: "# Hello".into(),
                    outputs: vec![],
                    execution_count: None,
                    metadata: Value::Null,
                },
            ],
            metadata: Value::Null,
        };

        let mut new = old.clone();
        new.cells[0].source = "x = 2".into(); // Modify cell 0
        new.cells.push(NotebookCell {
            // Add cell 2
            cell_type: CellType::Code,
            source: "y = 3".into(),
            outputs: vec![],
            execution_count: None,
            metadata: Value::Null,
        });

        let diff = nb_diff(&old, &new);
        assert!(
            diff.iter()
                .any(|op| matches!(op, CellDiffOp::Modify { index: 0, .. })),
            "must detect modification of cell 0"
        );
        assert!(
            diff.iter()
                .any(|op| matches!(op, CellDiffOp::Add { index: 2, .. })),
            "must detect addition of cell 2"
        );
    }

    #[tokio::test]
    async fn nb_reader_over_size_limit_returns_error() {
        let (_tmp, ctx) = temp_ctx().await;
        let nb_path = ctx.cwd.join("huge.ipynb");
        {
            use std::io::{Seek, SeekFrom, Write};
            let mut f = std::fs::File::create(&nb_path).expect("create");
            f.seek(SeekFrom::Start(super::super::size_guard::limits::IPYNB + 1))
                .expect("seek");
            f.write_all(b"\0").expect("write");
        }

        let result = run_read(serde_json::json!({ "path": "huge.ipynb" }), ctx).await;
        assert!(result.is_error, "must reject oversized file");
        let msg = result.output["error"].as_str().expect("error msg");
        assert!(
            msg.contains("too large") || msg.contains("exceeds"),
            "got: {msg}"
        );
    }
}

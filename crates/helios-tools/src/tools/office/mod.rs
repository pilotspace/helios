//! Office-file tool suite — Phase 18.
//!
//! Tools:
//! - [`docx`] — `DocxReadTool` + `DocxWriteTool` (via `docx-rs`)
//! - [`xlsx`] — `XlsxReadTool` + `XlsxWriteTool` (via `calamine` + `umya-spreadsheet`)
//! - [`pdf`] — `PdfReadTool` (via `pdf-extract`)
//! - [`notebook`] — `NbReadTool` (Jupyter `.ipynb` reader + cell-diff)
//! - [`size_guard`] — shared file-size enforcement middleware

pub mod docx;
pub mod notebook;
pub mod pdf;
pub mod size_guard;
pub mod xlsx;

pub use docx::{DocxReadTool, DocxWriteTool};
pub use notebook::NbReadTool;
pub use pdf::PdfReadTool;
pub use size_guard::{FileSizeGuard, OfficeFormat};
pub use xlsx::{XlsxReadTool, XlsxWriteTool};

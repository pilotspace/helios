//! `FileSizeGuard` — per-format size-limit enforcement for office tool parsers.
//!
//! Called before any parse begins. Returns [`ToolError::FileTooLarge`] for
//! over-limit files so the Studio UI can render a "file too large — open
//! externally" banner rather than attempting a multi-minute parse.
//!
//! Size limits (per PLAN.md T5):
//! - DOCX: 10 MB
//! - XLSX: 25 MB
//! - PDF:  100 MB
//! - ipynb: 5 MB

use helios_core::error::{HeliosError, HeliosResult, ToolError};
use std::path::Path;

/// Size limits in bytes for each supported office format.
pub mod limits {
    /// DOCX maximum parse size: 10 MiB.
    pub const DOCX: u64 = 10 * 1024 * 1024;
    /// XLSX maximum parse size: 25 MiB.
    pub const XLSX: u64 = 25 * 1024 * 1024;
    /// PDF maximum parse size: 100 MiB.
    pub const PDF: u64 = 100 * 1024 * 1024;
    /// Jupyter notebook maximum parse size: 5 MiB.
    pub const IPYNB: u64 = 5 * 1024 * 1024;
}

/// File format discriminant for size-limit lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfficeFormat {
    /// Microsoft Word Open XML document.
    Docx,
    /// Microsoft Excel Open XML workbook.
    Xlsx,
    /// Portable Document Format.
    Pdf,
    /// Jupyter Notebook.
    Ipynb,
}

impl OfficeFormat {
    /// Per-format size limit in bytes.
    #[must_use]
    pub fn limit(self) -> u64 {
        match self {
            Self::Docx => limits::DOCX,
            Self::Xlsx => limits::XLSX,
            Self::Pdf => limits::PDF,
            Self::Ipynb => limits::IPYNB,
        }
    }
}

/// Check that `path` is within the per-format size limit.
///
/// Returns `Ok(file_size_bytes)` if the file is within limit.
/// Returns `Err(HeliosError::Tool(ToolError::FileTooLarge { .. }))` if
/// the file exceeds the limit.
///
/// # Errors
///
/// - `HeliosError::Tool(ToolError::IoError(_))` if `tokio::fs::metadata` fails.
/// - `HeliosError::Tool(ToolError::FileTooLarge { .. })` if file exceeds limit.
pub async fn check(path: &Path, format: OfficeFormat) -> HeliosResult<u64> {
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| HeliosError::Tool(ToolError::IoError(e)))?;
    let bytes = meta.len();
    let limit = format.limit();
    if bytes > limit {
        return Err(HeliosError::Tool(ToolError::FileTooLarge { bytes, limit }));
    }
    Ok(bytes)
}

/// Marker type for use as a public re-export in [`super`]. The functional
/// API is the free functions [`check`] and [`check_bytes`].
pub struct FileSizeGuard;

/// Validate raw bytes length (for in-memory content, not filesystem paths).
///
/// Useful when content is already loaded (e.g., from scratchpad or test fixture bytes).
///
/// # Errors
///
/// Returns `Err(HeliosError::Tool(ToolError::FileTooLarge { .. }))` if `bytes > limit`.
pub fn check_bytes(bytes: u64, format: OfficeFormat) -> HeliosResult<()> {
    let limit = format.limit();
    if bytes > limit {
        return Err(HeliosError::Tool(ToolError::FileTooLarge { bytes, limit }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn guard_passes_under_limit() {
        // A 1-byte file is well under any format's limit.
        assert!(check_bytes(1, OfficeFormat::Docx).is_ok());
        assert!(check_bytes(1, OfficeFormat::Xlsx).is_ok());
        assert!(check_bytes(1, OfficeFormat::Pdf).is_ok());
        assert!(check_bytes(1, OfficeFormat::Ipynb).is_ok());
    }

    #[test]
    fn guard_rejects_over_limit_with_correct_variant() {
        let result = check_bytes(limits::DOCX + 1, OfficeFormat::Docx);
        assert!(result.is_err(), "must reject oversized DOCX");
        match result.unwrap_err() {
            HeliosError::Tool(ToolError::FileTooLarge { bytes, limit }) => {
                assert_eq!(bytes, limits::DOCX + 1);
                assert_eq!(limit, limits::DOCX);
            },
            other => panic!("expected FileTooLarge, got {other:?}"),
        }
    }

    #[test]
    fn guard_correct_limit_per_format() {
        // Each format has the right limit value.
        assert_eq!(OfficeFormat::Docx.limit(), limits::DOCX);
        assert_eq!(OfficeFormat::Xlsx.limit(), limits::XLSX);
        assert_eq!(OfficeFormat::Pdf.limit(), limits::PDF);
        assert_eq!(OfficeFormat::Ipynb.limit(), limits::IPYNB);

        // Exact limit passes; one byte over fails.
        assert!(check_bytes(limits::XLSX, OfficeFormat::Xlsx).is_ok());
        assert!(check_bytes(limits::XLSX + 1, OfficeFormat::Xlsx).is_err());
    }

    #[tokio::test]
    async fn guard_filesystem_path_under_limit() {
        let mut tmp = NamedTempFile::new().expect("tempfile");
        tmp.write_all(b"hello").expect("write");
        let result = check(tmp.path(), OfficeFormat::Docx).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), 5);
    }

    #[tokio::test]
    async fn guard_filesystem_path_missing_returns_io_error() {
        let path = std::path::Path::new("/tmp/helios_test_nonexistent_xyz_12345.bin");
        let result = check(path, OfficeFormat::Pdf).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            HeliosError::Tool(ToolError::IoError(_)) => {},
            other => panic!("expected IoError, got {other:?}"),
        }
    }
}

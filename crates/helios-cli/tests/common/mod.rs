//! Shared test helpers for `helios-cli` integration tests.
//!
//! `common/` is extended append-only by later waves — never redeclare
//! existing helpers (see 08-TASK-GRAPH.md File Ownership Matrix).

use std::fs;
use std::path::Path;

/// Write `body` into `dir/file`, creating parent directories as needed.
pub fn tmp_layer(dir: &Path, file: &str, body: &str) {
    let full = dir.join(file);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(&full, body).expect("write layer");
}

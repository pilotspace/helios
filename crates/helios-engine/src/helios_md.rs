//! HELIOS.md composer — ancestor-walk + section-header last-wins + 200 KiB cap
//! (ENG-08, CONTEXT D-24 amended, D-25).
//!
//! # Walk semantics (D-24 amended, revision iteration 1 W2)
//!
//! Composition layers in this order — later layers win on duplicate section
//! headers during the merge step:
//!
//! 1. `/etc/helios/HELIOS.md` (enterprise)
//! 2. `$USER_HOME/.helios/HELIOS.md` (user)
//! 3. Project ancestor walk — see [`walk_up`]. Emitted deepest-first (project
//!    root LAST) so the project root body wins any section-header collision.
//!
//! # 200 KiB budget
//!
//! After merging, the composed text is truncated at a char-boundary to at
//! most [`MAX_COMPOSED_BYTES`] bytes. Truncation uses
//! `str::floor_char_boundary` so the output remains valid UTF-8.

use std::path::{Path, PathBuf};

use helios_core::error::HeliosResult;

/// 200 KiB cap on the composed HELIOS.md blob (D-24).
pub const MAX_COMPOSED_BYTES: usize = 200 * 1024;

/// HELIOS.md composer — configurable byte budget.
#[derive(Debug, Clone)]
pub struct HeliosMd {
    /// Maximum composed byte size (inclusive upper bound).
    pub max_bytes: usize,
}

impl Default for HeliosMd {
    fn default() -> Self {
        Self {
            max_bytes: MAX_COMPOSED_BYTES,
        }
    }
}

impl HeliosMd {
    /// Compose the final HELIOS.md by walking enterprise → user → project
    /// ancestors, merging by section header with last-wins, and truncating
    /// at the byte budget.
    ///
    /// # Errors
    ///
    /// Propagates any filesystem error that is not `NotFound` (e.g., permission
    /// denied). Missing files at every layer are tolerated — the compose
    /// returns an empty string in that case.
    pub fn compose(&self, cwd: &Path, user_home: &Path) -> HeliosResult<String> {
        let mut layers: Vec<String> = Vec::new();
        if let Some(s) = read_if_exists(Path::new("/etc/helios/HELIOS.md"))? {
            layers.push(s);
        }
        if let Some(s) = read_if_exists(&user_home.join(".helios/HELIOS.md"))? {
            layers.push(s);
        }
        // Ancestor walk — cwd first, project root last. D-24 amended: project
        // root wins last on duplicate section headers (no reverse).
        for dir in walk_up(cwd) {
            if let Some(s) = read_if_exists(&dir.join("HELIOS.md"))? {
                layers.push(s);
            }
        }
        let merged = merge_last_wins(&layers);
        Ok(truncate(merged, self.max_bytes))
    }
}

/// Read the file at `p`, returning `Ok(None)` on `NotFound` and propagating
/// any other `io::Error`.
fn read_if_exists(p: &Path) -> HeliosResult<Option<String>> {
    match std::fs::read_to_string(p) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Walks from `start` through its ancestors (cwd → parent → … → project root),
/// collecting every HELIOS.md found. Deepest-first (cwd first, project root
/// last) so project root wins last in section-header merge per D-24 amended
/// semantics (revision iteration 1 W2).
///
/// This matches claude-code behavior (trace B §6: "cwd and parent
/// directories") — an ANCESTOR walk, NOT descendant recursion. When cwd is
/// `/project/frontend/src`, the returned vector is
/// `["/project/frontend/src", "/project/frontend", "/project", "/"]`.
///
/// NOTE: the returned paths are directories, not file paths. The caller
/// joins `HELIOS.md` to each before reading.
fn walk_up(start: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut cur: Option<&Path> = Some(start);
    while let Some(p) = cur {
        v.push(p.to_path_buf());
        cur = p.parent();
    }
    // No reverse — cwd first, project root last. merge_last_wins will
    // cause project root to override cwd on duplicate headers, which is
    // the D-24 amended intent.
    v
}

/// Merge multiple HELIOS.md bodies by section header with last-wins
/// semantics. A "section" is a block beginning with a line that starts
/// with `#` (markdown heading) and ending just before the next heading line.
/// Content preceding the first heading is grouped under a synthetic empty
/// header (`""`) and merged identically.
fn merge_last_wins(layers: &[String]) -> String {
    use std::collections::HashMap;

    // Preserve first-insertion order of headers while allowing later layers
    // to overwrite body content.
    let mut order: Vec<String> = Vec::new();
    let mut sections: HashMap<String, String> = HashMap::new();

    for body in layers {
        let mut cur_hdr = String::new(); // preamble bucket
        let mut cur_body = String::new();
        for line in body.lines() {
            if line.starts_with('#') {
                // Flush previous section into the map.
                if !cur_body.is_empty() || sections.contains_key(&cur_hdr) || !cur_hdr.is_empty() {
                    if !order.iter().any(|h| h == &cur_hdr) {
                        order.push(cur_hdr.clone());
                    }
                    sections.insert(cur_hdr.clone(), std::mem::take(&mut cur_body));
                }
                cur_hdr = line.to_string();
                cur_body.clear();
                cur_body.push_str(line);
                cur_body.push('\n');
            } else {
                cur_body.push_str(line);
                cur_body.push('\n');
            }
        }
        // Flush trailing section.
        if !cur_body.is_empty() || !cur_hdr.is_empty() {
            if !order.iter().any(|h| h == &cur_hdr) {
                order.push(cur_hdr.clone());
            }
            sections.insert(cur_hdr.clone(), cur_body);
        }
    }

    let mut out = String::new();
    for h in &order {
        if let Some(body) = sections.get(h) {
            out.push_str(body);
        }
    }
    out
}

/// Truncate `s` to at most `max_bytes` bytes, cutting at a UTF-8 char
/// boundary. Uses `str::floor_char_boundary` (stable in MSRV 1.94).
fn truncate(s: String, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s;
    }
    let cut = s.floor_char_boundary(max_bytes);
    let mut s = s;
    s.truncate(cut);
    s
}

#[cfg(test)]
mod tests {
    use super::{HeliosMd, MAX_COMPOSED_BYTES, merge_last_wins, truncate, walk_up};
    use std::path::{Path, PathBuf};

    #[test]
    fn test_walk_up_is_deepest_first() {
        let p = Path::new("/a/b/c");
        let v = walk_up(p);
        assert_eq!(v[0], PathBuf::from("/a/b/c"));
        assert_eq!(v.last().expect("nonempty"), &PathBuf::from("/"));
    }

    #[test]
    fn test_200kib_truncation_at_char_boundary() {
        // Fill with a multi-byte char; naive .chars().take would over-count
        // bytes. `floor_char_boundary` must land on a boundary.
        let s: String = "é".repeat(200_000); // 400_000 bytes
        let out = truncate(s, MAX_COMPOSED_BYTES);
        assert!(out.len() <= MAX_COMPOSED_BYTES);
        // Must still be valid UTF-8 (the String type enforces it, but the
        // truncate must not panic — round-trip check).
        let _ = out.as_str();
    }

    #[test]
    fn test_truncate_passthrough_when_under_budget() {
        let s = "hello".to_string();
        let out = truncate(s.clone(), MAX_COMPOSED_BYTES);
        assert_eq!(out, s);
    }

    #[test]
    fn test_merge_last_wins_overrides_duplicate_headers() {
        let a = "# H\nalpha\n".to_string();
        let b = "# H\nbeta\n".to_string();
        let out = merge_last_wins(&[a, b]);
        assert!(out.contains("beta"));
        assert!(!out.contains("alpha"));
    }

    #[test]
    fn test_merge_last_wins_preserves_non_overlap() {
        let a = "# A\na body\n".to_string();
        let b = "# B\nb body\n".to_string();
        let out = merge_last_wins(&[a, b]);
        assert!(out.contains("a body"));
        assert!(out.contains("b body"));
    }

    #[test]
    fn test_missing_file_tolerance() {
        let dir = tempfile::tempdir().expect("tempdir");
        let md = HeliosMd::default();
        let s = md.compose(dir.path(), dir.path()).expect("compose");
        assert!(s.is_empty());
    }
}

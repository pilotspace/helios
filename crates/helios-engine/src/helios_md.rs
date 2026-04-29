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
//! # `paths:` frontmatter glob-conditional gating
//!
//! Each HELIOS.md file may contain YAML frontmatter (between `---` delimiters)
//! with a `paths:` field listing glob patterns. When present, the file is only
//! included when at least one pattern matches a file in the current working
//! directory. Files without frontmatter are always included (backward
//! compatible). Frontmatter is stripped from composed output.
//!
//! # 200 KiB budget
//!
//! After merging, the composed text is truncated at a char-boundary to at
//! most [`MAX_COMPOSED_BYTES`] bytes. Truncation uses
//! `str::floor_char_boundary` so the output remains valid UTF-8.

use std::path::{Path, PathBuf};

use helios_core::error::HeliosResult;
use helios_core::id::SessionId;
use helios_core::memory::RecallQuery;
use helios_core::traits::MemoryPort;
use tracing::warn;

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
    /// Each HELIOS.md file may contain YAML frontmatter (between `---`
    /// delimiters) with a `paths:` field listing glob patterns. When present,
    /// the file is only included if at least one pattern matches a file in
    /// `cwd`. Files without frontmatter are always included (backward
    /// compatible). Frontmatter is stripped from the composed output.
    ///
    /// # Errors
    ///
    /// Propagates any filesystem error that is not `NotFound` (e.g., permission
    /// denied). Missing files at every layer are tolerated — the compose
    /// returns an empty string in that case.
    pub fn compose(&self, cwd: &Path, user_home: &Path) -> HeliosResult<String> {
        let mut layers: Vec<String> = Vec::new();
        if let Some(s) = read_layer(Path::new("/etc/helios/HELIOS.md"), cwd)? {
            layers.push(s);
        }
        if let Some(s) = read_layer(&user_home.join(".helios/HELIOS.md"), cwd)? {
            layers.push(s);
        }
        // Ancestor walk — cwd first, project root last. D-24 amended: project
        // root wins last on duplicate section headers (no reverse).
        for dir in walk_up(cwd) {
            if let Some(s) = read_layer(&dir.join("HELIOS.md"), cwd)? {
                layers.push(s);
            }
        }
        let merged = merge_last_wins(&layers);
        Ok(truncate(merged, self.max_bytes))
    }

    /// Compose the final HELIOS.md with Lunaris consolidated facts injected as
    /// a layer between the user layer and the project ancestor walk.
    ///
    /// The 7-layer merge order is (later layers win on duplicate section
    /// headers):
    ///
    /// - Layer 1: `/etc/helios/HELIOS.md` (enterprise)
    /// - Layer 2: `$USER_HOME/.helios/HELIOS.md` (user)
    /// - Layer 3: **Consolidated facts** — episodes recalled from `memory`
    ///   with source prefix `helios:consolidate` (scoped to `session_id`).
    ///   Multiple episodes are concatenated with `\n`; an empty recall is
    ///   silently skipped so output is byte-identical to [`compose`].
    /// - Layers 4–N: Project ancestor walk — same as [`compose`]
    ///   (deepest-first, project root last so it wins on conflicts).
    ///
    /// Section-header collision semantics: later layers win (last-wins merge
    /// via [`merge_last_wins`]). Project root still overrides consolidated
    /// facts because it is pushed into `layers` after the consolidated layer.
    ///
    /// # Errors
    ///
    /// Propagates [`MemoryPort::recall`] errors and any filesystem error from
    /// the ancestor walk that is not `NotFound`.
    pub async fn compose_with_memory<M: MemoryPort>(
        &self,
        cwd: &Path,
        user_home: &Path,
        memory: &M,
        session_id: SessionId,
    ) -> HeliosResult<String> {
        let mut layers: Vec<String> = Vec::new();

        // Layer 1: enterprise
        if let Some(s) = read_layer(Path::new("/etc/helios/HELIOS.md"), cwd)? {
            layers.push(s);
        }
        // Layer 2: user
        if let Some(s) = read_layer(&user_home.join(".helios/HELIOS.md"), cwd)? {
            layers.push(s);
        }

        // Layer 3: consolidated facts from Lunaris.
        // top_k=50 bounds the fetch; source filter isolates consolidator output.
        let episodes = memory
            .recall(RecallQuery {
                session_id,
                query: "helios:consolidate".to_owned(),
                top_k: 50,
                filter: Some("source LIKE 'helios:consolidate/%'".to_owned()),
                as_of: None,
                conversation_id: None,
            })
            .await?;
        if !episodes.is_empty() {
            let mut consolidated = episodes
                .iter()
                .map(|e| e.content.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            // Ensure the consolidated block ends with a newline so section
            // headers in the next layer are not glued to the last line.
            if !consolidated.ends_with('\n') {
                consolidated.push('\n');
            }
            layers.push(consolidated);
        }

        // Layers 4–N: project ancestor walk (deepest-first, root last).
        for dir in walk_up(cwd) {
            if let Some(s) = read_layer(&dir.join("HELIOS.md"), cwd)? {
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

/// Read a HELIOS.md layer, applying `paths:` frontmatter glob-conditional
/// gating. If the file contains frontmatter with `paths:` patterns, it is
/// only included when at least one pattern matches a file in `cwd`.
/// Frontmatter is stripped from the returned body.
///
/// Returns `Ok(None)` when the file does not exist or is gated out by
/// non-matching glob patterns.
fn read_layer(p: &Path, cwd: &Path) -> HeliosResult<Option<String>> {
    let Some(raw) = read_if_exists(p)? else {
        return Ok(None);
    };

    let (patterns, body) = parse_frontmatter(&raw);

    match patterns {
        // Frontmatter with non-empty patterns — check glob match against cwd.
        Some(ref pats) if !pats.is_empty() => {
            if should_include(pats, cwd) {
                Ok(Some(body))
            } else {
                Ok(None)
            }
        },
        // No frontmatter, or empty patterns list — always include.
        _ => Ok(Some(body)),
    }
}

/// Parse YAML frontmatter from a HELIOS.md file, extracting `paths:` glob
/// patterns.
///
/// Frontmatter is delimited by `---\n` at the start of the content and a
/// subsequent `\n---\n` (or `\n---` at EOF). If valid frontmatter is found,
/// the `paths:` field is extracted as a list of glob pattern strings. The
/// body after the closing delimiter is returned separately.
///
/// Returns `(Some(patterns), body)` when frontmatter with `paths:` is found,
/// or `(None, full_content)` when no frontmatter is present or it is
/// malformed. Invalid frontmatter is a silent fallback — the file is
/// included unconditionally.
fn parse_frontmatter(content: &str) -> (Option<Vec<String>>, String) {
    // Frontmatter must start at the very beginning of the file.
    if !content.starts_with("---\n") {
        return (None, content.to_owned());
    }

    // Find the closing `---` delimiter. Search starts after the opening `---\n`.
    let after_open = &content[4..]; // skip "---\n"
    let close_pos = if let Some(pos) = after_open.find("\n---\n") {
        pos
    } else if after_open.ends_with("\n---") {
        after_open.len() - 3
    } else {
        // No valid closing delimiter — treat as no frontmatter.
        warn!("HELIOS.md frontmatter missing closing delimiter, including file as-is");
        return (None, content.to_owned());
    };

    let yaml_block = &after_open[..close_pos];
    let body_start = 4 + close_pos + 1 + 4; // "---\n" + yaml + "\n---\n"

    // Body is everything after the closing `---\n`.
    let body = if body_start <= content.len() {
        &content[body_start..]
    } else {
        ""
    };

    // Parse the `paths:` key from the YAML block manually.
    let patterns = parse_paths_from_yaml(yaml_block);

    (patterns, body.to_owned())
}

/// Extract `paths:` list entries from a simple YAML block.
///
/// Looks for a line starting with `paths:` and then collects subsequent
/// indented lines matching `  - "pattern"`, `  - 'pattern'`, or
/// `  - pattern` (bare). Stops collecting when a non-indented, non-empty
/// line is encountered.
fn parse_paths_from_yaml(yaml: &str) -> Option<Vec<String>> {
    let mut in_paths = false;
    let mut patterns: Vec<String> = Vec::new();

    for line in yaml.lines() {
        let trimmed = line.trim();

        if let Some(after_key) = trimmed.strip_prefix("paths:") {
            // Check for inline value after `paths:` (e.g., `paths: []`).
            let after_key = after_key.trim();
            if after_key.is_empty() {
                // Block-style list follows on subsequent lines.
                in_paths = true;
                continue;
            }
            // Ignore inline values — we only support block-style `- pattern`.
            in_paths = false;
            continue;
        }

        if in_paths {
            // List items are indented and start with `- `.
            if let Some(item) = trimmed.strip_prefix("- ") {
                let pattern = strip_quotes(item.trim());
                if !pattern.is_empty() {
                    patterns.push(pattern);
                }
            } else if trimmed.is_empty() {
                // Blank line inside the list — skip.
            } else {
                // Non-list-item, non-blank line — end of `paths:` block.
                break;
            }
        }
    }

    if patterns.is_empty() && !in_paths {
        // No `paths:` key found at all.
        return None;
    }

    Some(patterns)
}

/// Strip surrounding single or double quotes from a string value.
fn strip_quotes(s: &str) -> String {
    if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}

/// Check whether at least one glob pattern matches a file within `cwd`.
///
/// Each pattern is joined with `cwd` (e.g., `cwd/**/*.rs`) and evaluated
/// using [`glob::glob`]. Returns `true` if any pattern produces at least
/// one matching filesystem entry.
fn should_include(patterns: &[String], cwd: &Path) -> bool {
    for pattern in patterns {
        let full = format!("{}/{}", cwd.display(), pattern);
        match glob::glob(&full) {
            Ok(mut paths) => {
                if paths.any(|entry| entry.is_ok()) {
                    return true;
                }
            },
            Err(e) => {
                warn!(
                    pattern = %pattern,
                    error = %e,
                    "invalid glob pattern in HELIOS.md frontmatter, skipping"
                );
            },
        }
    }
    false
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
    use super::{
        HeliosMd, MAX_COMPOSED_BYTES, merge_last_wins, parse_frontmatter, parse_paths_from_yaml,
        should_include, strip_quotes, truncate, walk_up,
    };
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

    // ---- parse_frontmatter unit tests ----

    #[test]
    fn test_parse_frontmatter_with_paths() {
        let content = "---\npaths:\n  - \"**/*.rs\"\n---\n# Body\nhello\n";
        let (pats, body) = parse_frontmatter(content);
        assert_eq!(pats, Some(vec!["**/*.rs".to_string()]));
        assert_eq!(body, "# Body\nhello\n");
    }

    #[test]
    fn test_parse_frontmatter_no_frontmatter() {
        let content = "# Body\nhello\n";
        let (pats, body) = parse_frontmatter(content);
        assert!(pats.is_none(), "no frontmatter means None");
        assert_eq!(body, content);
    }

    #[test]
    fn test_parse_frontmatter_missing_closing_delimiter() {
        let content = "---\npaths:\n  - \"**/*.rs\"\n# Body\nhello\n";
        let (pats, body) = parse_frontmatter(content);
        assert!(pats.is_none(), "malformed frontmatter returns None");
        assert_eq!(body, content, "malformed frontmatter returns full content");
    }

    #[test]
    fn test_parse_frontmatter_multiple_patterns() {
        let content = "---\npaths:\n  - \"**/*.rs\"\n  - \"**/*.toml\"\n---\n# Body\n";
        let (pats, body) = parse_frontmatter(content);
        assert_eq!(
            pats,
            Some(vec!["**/*.rs".to_string(), "**/*.toml".to_string()])
        );
        assert_eq!(body, "# Body\n");
    }

    // ---- parse_paths_from_yaml unit tests ----

    #[test]
    fn test_parse_paths_from_yaml_block_style() {
        let yaml = "paths:\n  - \"**/*.rs\"\n  - '**/*.toml'\n  - **/*.md";
        let pats = parse_paths_from_yaml(yaml);
        assert_eq!(
            pats,
            Some(vec![
                "**/*.rs".to_string(),
                "**/*.toml".to_string(),
                "**/*.md".to_string(),
            ])
        );
    }

    #[test]
    fn test_parse_paths_from_yaml_no_paths_key() {
        let yaml = "title: hello\nauthor: world";
        let pats = parse_paths_from_yaml(yaml);
        assert!(pats.is_none());
    }

    #[test]
    fn test_parse_paths_from_yaml_empty_list() {
        let yaml = "paths:";
        let pats = parse_paths_from_yaml(yaml);
        // `paths:` with no list items → Some(empty vec).
        assert_eq!(pats, Some(vec![]));
    }

    // ---- strip_quotes unit tests ----

    #[test]
    fn test_strip_quotes_double() {
        assert_eq!(strip_quotes("\"hello\""), "hello");
    }

    #[test]
    fn test_strip_quotes_single() {
        assert_eq!(strip_quotes("'hello'"), "hello");
    }

    #[test]
    fn test_strip_quotes_bare() {
        assert_eq!(strip_quotes("hello"), "hello");
    }

    // ---- should_include unit tests ----

    #[test]
    fn test_should_include_matching() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("test.rs"), "fn main() {}").expect("write");
        assert!(should_include(&["**/*.rs".to_string()], dir.path()));
    }

    #[test]
    fn test_should_include_no_match() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("test.rs"), "fn main() {}").expect("write");
        assert!(!should_include(&["**/*.py".to_string()], dir.path()));
    }

    #[test]
    fn test_should_include_empty_patterns() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Empty patterns → no match possible.
        assert!(!should_include(&[], dir.path()));
    }
}

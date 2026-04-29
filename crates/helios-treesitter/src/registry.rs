//! [`ParserRegistry`] — central plugin registry and parse entry point.
//!
//! On construction, `ParserRegistry::new()` registers all plugins enabled via
//! Cargo features. Plugins are stored as `Arc<dyn LanguagePlugin>` so the
//! registry can be shared across threads as `Arc<ParserRegistry>`.
//!
//! The registry picks the plugin for a file by extension. If no plugin matches,
//! the plaintext fallback is used (line-window chunking, empty outline).

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use crate::LanguagePlugin;
use crate::error::TsResult;
use crate::types::{Chunk, LanguageId, Outline};

/// Thread-safe registry of [`LanguagePlugin`] implementations.
///
/// Construct once (e.g., in `AppState`) and share as `Arc<ParserRegistry>`.
pub struct ParserRegistry {
    /// Map from lowercase file extension to plugin.
    by_extension: HashMap<String, Arc<dyn LanguagePlugin>>,
    /// Map from language id string to plugin (for direct lookup).
    by_language: HashMap<String, Arc<dyn LanguagePlugin>>,
}

impl ParserRegistry {
    /// Build a registry pre-populated with all feature-enabled plugins.
    #[must_use]
    pub fn new() -> Self {
        let mut reg = Self {
            by_extension: HashMap::new(),
            by_language: HashMap::new(),
        };

        #[cfg(feature = "lang-rust")]
        reg.register(Arc::new(crate::lang::rust::RustPlugin::new()));

        #[cfg(feature = "lang-typescript")]
        reg.register(Arc::new(
            crate::lang::typescript::TypeScriptPlugin::new_typescript(),
        ));

        #[cfg(feature = "lang-typescript")]
        reg.register(Arc::new(
            crate::lang::typescript::TypeScriptPlugin::new_tsx(),
        ));

        #[cfg(feature = "lang-javascript")]
        reg.register(Arc::new(crate::lang::javascript::JavaScriptPlugin::new()));

        #[cfg(feature = "lang-python")]
        reg.register(Arc::new(crate::lang::python::PythonPlugin::new()));

        #[cfg(feature = "lang-go")]
        reg.register(Arc::new(crate::lang::go::GoPlugin::new()));

        #[cfg(feature = "lang-java")]
        reg.register(Arc::new(crate::lang::java::JavaPlugin::new()));

        #[cfg(feature = "lang-c")]
        reg.register(Arc::new(crate::lang::c::CPlugin::new()));

        #[cfg(feature = "lang-cpp")]
        reg.register(Arc::new(crate::lang::cpp::CppPlugin::new()));

        #[cfg(feature = "lang-ruby")]
        reg.register(Arc::new(crate::lang::ruby::RubyPlugin::new()));

        #[cfg(feature = "lang-swift")]
        reg.register(Arc::new(crate::lang::swift::SwiftPlugin::new()));

        #[cfg(feature = "lang-kotlin")]
        reg.register(Arc::new(crate::lang::kotlin::KotlinPlugin::new()));

        #[cfg(feature = "lang-markdown")]
        reg.register(Arc::new(crate::lang::markdown::MarkdownPlugin::new()));

        reg
    }

    /// Register a plugin; overwrites existing registrations for the same
    /// extensions and language id.
    pub fn register(&mut self, plugin: Arc<dyn LanguagePlugin>) {
        let lang_id = plugin.id().to_string();
        for ext in plugin.extensions() {
            self.by_extension
                .insert((*ext).to_owned(), Arc::clone(&plugin));
        }
        self.by_language.insert(lang_id, plugin);
    }

    /// Look up a plugin by file extension (case-insensitive).
    ///
    /// Returns `None` when no plugin is registered for the extension.
    #[must_use]
    pub fn plugin_for_ext(&self, ext: &str) -> Option<Arc<dyn LanguagePlugin>> {
        self.by_extension.get(&ext.to_lowercase()).cloned()
    }

    /// Look up a plugin by language id.
    ///
    /// Returns `None` when no plugin is registered for the id.
    #[must_use]
    pub fn plugin_for_language(&self, lang: &str) -> Option<Arc<dyn LanguagePlugin>> {
        self.by_language.get(lang).cloned()
    }

    /// Detect the language plugin for a path, falling back to plaintext.
    #[must_use]
    pub fn detect_plugin(&self, path: &Path) -> Option<Arc<dyn LanguagePlugin>> {
        let ext = path.extension()?.to_str()?.to_lowercase();
        self.plugin_for_ext(&ext)
    }

    /// Parse `content` for the language detected from `path`, producing an
    /// [`Outline`]. Uses the plaintext fallback when no plugin matches.
    ///
    /// This method is CPU-bound. Call it via `tokio::task::spawn_blocking`
    /// when used from async code.
    ///
    /// # Errors
    ///
    /// Returns [`crate::TsError::ParseFailed`] if the language plugin fails to parse.
    pub fn outline(&self, path: &Path, content: &str) -> TsResult<Outline> {
        if let Some(plugin) = self.detect_plugin(path) {
            let tree = plugin.parse(content)?;
            Ok(plugin.outline(&tree, content))
        } else {
            Ok(plaintext_outline(content))
        }
    }

    /// Return semantic chunks for `content`, detected from `path`.
    ///
    /// Falls back to line-window chunking for unknown file types.
    ///
    /// This method is CPU-bound. Call it via `tokio::task::spawn_blocking`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::TsError::ParseFailed`] if the language plugin fails to parse.
    pub fn chunks(&self, path: &Path, content: &str, target_tokens: usize) -> TsResult<Vec<Chunk>> {
        if let Some(plugin) = self.detect_plugin(path) {
            let tree = plugin.parse(content)?;
            Ok(plugin.semantic_chunks(&tree, content, target_tokens * 4))
        } else {
            Ok(plaintext_chunks(content, target_tokens))
        }
    }

    /// Find the definition range at `byte_offset` within `content` for the
    /// language detected from `path`. Returns `None` when no declaration is
    /// found at that offset or for plaintext files.
    ///
    /// # Errors
    ///
    /// Returns [`crate::TsError::ParseFailed`] if the language plugin fails to parse.
    pub fn defn_at(
        &self,
        path: &Path,
        content: &str,
        byte_offset: usize,
    ) -> TsResult<Option<std::ops::Range<usize>>> {
        let Some(plugin) = self.detect_plugin(path) else {
            return Ok(None);
        };
        let tree = plugin.parse(content)?;
        let defs = plugin.definitions_in_file(&tree, content);
        // Return the first definition whose byte_range contains the offset.
        Ok(defs
            .into_iter()
            .find(|d| d.byte_range.contains(&byte_offset))
            .map(|d| d.byte_range))
    }

    /// Async wrapper for [`Self::outline`]. Spawns the CPU-bound parse on the
    /// blocking thread pool via [`tokio::task::spawn_blocking`].
    ///
    /// # Errors
    ///
    /// Propagates [`crate::TsError::ParseFailed`] from the language plugin.
    pub async fn outline_async(self: Arc<Self>, path: std::path::PathBuf, content: String) -> TsResult<Outline> {
        tokio::task::spawn_blocking(move || self.outline(&path, &content))
            .await
            .map_err(|e| crate::error::TsError::ParseFailed {
                path: None,
                reason: format!("spawn_blocking join error: {e}"),
            })?
    }

    /// Async wrapper for [`Self::chunks`]. Spawns the CPU-bound parse on the
    /// blocking thread pool.
    ///
    /// # Errors
    ///
    /// Propagates [`crate::TsError::ParseFailed`] from the language plugin.
    pub async fn chunks_async(
        self: Arc<Self>,
        path: std::path::PathBuf,
        content: String,
        target_tokens: usize,
    ) -> TsResult<Vec<Chunk>> {
        tokio::task::spawn_blocking(move || self.chunks(&path, &content, target_tokens))
            .await
            .map_err(|e| crate::error::TsError::ParseFailed {
                path: None,
                reason: format!("spawn_blocking join error: {e}"),
            })?
    }

    /// Async wrapper for [`Self::defn_at`]. Spawns the CPU-bound parse on the
    /// blocking thread pool.
    ///
    /// # Errors
    ///
    /// Propagates [`crate::TsError::ParseFailed`] from the language plugin.
    pub async fn defn_at_async(
        self: Arc<Self>,
        path: std::path::PathBuf,
        content: String,
        byte_offset: usize,
    ) -> TsResult<Option<Range<usize>>> {
        tokio::task::spawn_blocking(move || self.defn_at(&path, &content, byte_offset))
            .await
            .map_err(|e| crate::error::TsError::ParseFailed {
                path: None,
                reason: format!("spawn_blocking join error: {e}"),
            })?
    }

    /// Return the set of registered language ids.
    #[must_use]
    pub fn registered_languages(&self) -> Vec<LanguageId> {
        self.by_language
            .keys()
            .map(|k| LanguageId::new(k.clone()))
            .collect()
    }
}

impl Default for ParserRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Plaintext fallback
// ---------------------------------------------------------------------------

/// Return an empty outline with `language: "plaintext"`.
fn plaintext_outline(_content: &str) -> Outline {
    Outline {
        language: LanguageId::plaintext(),
        symbols: vec![],
    }
}

/// Divide `content` into line-window chunks of approximately `target_tokens`
/// tokens each.
fn plaintext_chunks(content: &str, target_tokens: usize) -> Vec<Chunk> {
    if content.is_empty() {
        return vec![];
    }
    // Approximate: 1 token ≈ 4 bytes.
    let target_bytes = (target_tokens * 4).max(64);
    let mut chunks = Vec::new();
    let mut start = 0usize;

    while start < content.len() {
        let end = (start + target_bytes).min(content.len());
        // Snap to the next newline boundary to avoid splitting mid-line.
        let end = if end < content.len() {
            content[end..]
                .find('\n')
                .map_or(content.len(), |rel| end + rel + 1)
        } else {
            content.len()
        };
        let slice = &content[start..end];
        let token_estimate = Chunk::estimate_tokens(slice);
        chunks.push(Chunk {
            language: LanguageId::plaintext(),
            symbol_path: String::new(),
            content: slice.to_owned(),
            start_byte: start,
            end_byte: end,
            token_estimate,
        });
        start = end;
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_registry_lookup_by_extension() {
        let reg = ParserRegistry::new();
        let plugin = reg.plugin_for_ext("rs");
        assert!(plugin.is_some(), "rust plugin must be registered");
        assert_eq!(plugin.unwrap().id().as_str(), "rust");
    }

    #[test]
    fn test_registry_unknown_extension_returns_none() {
        let reg = ParserRegistry::new();
        let plugin = reg.plugin_for_ext("xyz_unknown_lang_9999");
        assert!(plugin.is_none(), "unknown extension must return None");
    }

    #[test]
    fn test_plaintext_fallback_outline() {
        let reg = ParserRegistry::new();
        let path = PathBuf::from("mystery.xyz_unknown_9999");
        let outline = reg
            .outline(&path, "hello world")
            .expect("plaintext outline must not error");
        assert_eq!(
            outline.language.as_str(),
            "plaintext",
            "unknown extension must produce plaintext outline"
        );
    }

    #[test]
    fn test_plaintext_fallback_chunks_non_empty() {
        let reg = ParserRegistry::new();
        let path = PathBuf::from("file.xyz_unknown_9999");
        let chunks = reg
            .chunks(&path, "line one\nline two\nline three\n", 100)
            .expect("plaintext chunks must not error");
        assert!(
            !chunks.is_empty(),
            "plaintext fallback must produce at least one chunk"
        );
        for chunk in &chunks {
            assert_eq!(chunk.language.as_str(), "plaintext");
        }
    }

    #[test]
    fn test_registered_languages_contains_rust() {
        let reg = ParserRegistry::new();
        let langs = reg.registered_languages();
        let ids: Vec<&str> = langs.iter().map(|l| l.as_str()).collect();
        assert!(
            ids.contains(&"rust"),
            "rust must be in registered languages"
        );
    }
}

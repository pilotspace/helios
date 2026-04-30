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
    pub async fn outline_async(
        self: Arc<Self>,
        path: std::path::PathBuf,
        content: String,
    ) -> TsResult<Outline> {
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

    // ── T9 integration: all 10 languages produce ≥1 symbol or no panic ───────

    /// T9-1: outline across all 10 languages never panics and returns Ok.
    #[test]
    fn test_outline_all_languages_no_panic() {
        let cases: &[(&str, &str)] = &[
            ("lib.rs", "fn alpha() {}\nfn beta() {}\n"),
            ("main.ts", "function greet(): void {}\nclass Config {}\n"),
            ("app.js", "function hello() {}\nconst x = 1;\n"),
            ("mod.py", "def greet():\n    pass\nclass Foo:\n    pass\n"),
            (
                "main.go",
                "package main\nfunc main() {}\nfunc helper() {}\n",
            ),
            ("Foo.java", "public class Foo { public void bar() {} }"),
            ("lib.c", "int add(int a, int b) { return a + b; }\n"),
            ("lib.cpp", "class Widget {};\nvoid draw() {}\n"),
            ("app.rb", "def greet\n  'hi'\nend\nclass Animal\nend\n"),
            (
                "lib.swift",
                "func hello() -> String { return \"hi\" }\nclass Config {}\n",
            ),
        ];
        let reg = ParserRegistry::new();
        for (path_str, src) in cases {
            let path = PathBuf::from(path_str);
            let outline = reg
                .outline(&path, src)
                .unwrap_or_else(|e| panic!("outline failed for {path_str}: {e}"));
            assert!(
                !outline.symbols.is_empty(),
                "expected ≥1 symbol for {path_str}, got empty outline (language={})",
                outline.language.as_str()
            );
        }
    }

    /// T9-2: chunks across all 10 languages never panics and returns ≥1 chunk.
    #[test]
    fn test_chunks_all_languages_non_empty() {
        let cases: &[(&str, &str)] = &[
            ("lib.rs", "fn alpha() { let x = 1; }\n"),
            ("main.ts", "function greet(): void {}\n"),
            ("app.js", "function hello() {}\n"),
            ("mod.py", "def greet():\n    pass\n"),
            ("main.go", "package main\nfunc main() {}\n"),
            ("Foo.java", "public class Foo {}"),
            ("lib.c", "int add(int a, int b) { return a + b; }\n"),
            ("lib.cpp", "void draw() {}\n"),
            ("app.rb", "def greet\n  'hi'\nend\n"),
            ("lib.swift", "func hello() -> String { return \"hi\" }\n"),
        ];
        let reg = ParserRegistry::new();
        for (path_str, src) in cases {
            let path = PathBuf::from(path_str);
            let chunks = reg
                .chunks(&path, src, 800)
                .unwrap_or_else(|e| panic!("chunks failed for {path_str}: {e}"));
            assert!(!chunks.is_empty(), "expected ≥1 chunk for {path_str}");
        }
    }

    /// T9-3: random short strings fed to each language plugin must not panic.
    ///
    /// Uses proptest to fuzz each plugin with arbitrary UTF-8 content.
    /// The invariant is: parse either returns Ok or Err(TsError::ParseFailed),
    /// and must never panic (implicit by the test harness catching panics).
    #[test]
    fn test_proptest_no_panic_on_random_utf8() {
        // Proptest strategy: random string up to 256 bytes.
        let strategy = proptest::string::string_regex(".{0,256}").unwrap();
        let mut runner = proptest::test_runner::TestRunner::default();

        let cases: &[&str] = &[
            "lib.rs",
            "main.ts",
            "app.js",
            "mod.py",
            "main.go",
            "Foo.java",
            "lib.c",
            "lib.cpp",
            "app.rb",
            "lib.swift",
        ];

        runner
            .run(&strategy, |s| {
                let reg = ParserRegistry::new();
                for &path_str in cases {
                    let path = PathBuf::from(path_str);
                    // Must not panic — Ok or Err are both acceptable.
                    let _ = reg.outline(&path, &s);
                    let _ = reg.chunks(&path, &s, 100);
                }
                Ok(())
            })
            .expect("proptest must not find a failing case");
    }

    /// T9-4: cache key is content-addressed — identical content produces the
    /// same key regardless of path.
    #[test]
    fn test_cache_key_is_content_addressed() {
        use crate::cache::CacheKey;
        let content = b"fn foo() {}";
        let k1 = CacheKey::from_bytes(content);
        let k2 = CacheKey::from_bytes(content);
        assert_eq!(k1, k2, "same content must produce same cache key");

        let k3 = CacheKey::from_bytes(b"fn bar() {}");
        assert_ne!(k1, k3, "different content must produce different cache key");
    }

    /// T9-5: `DiskCache::put` followed by `get` returns the same entry.
    #[test]
    fn test_disk_cache_put_get_roundtrip() {
        use crate::cache::{CacheKey, DiskCache, make_entry};
        use crate::types::{Chunk, LanguageId, Outline};
        use tempfile::TempDir;

        let tmp = TempDir::new().expect("tempdir");
        let cache = DiskCache::with_default_cap(tmp.path().to_path_buf());

        let outline = Outline {
            language: LanguageId::new("rust"),
            symbols: vec![],
        };
        let chunks: Vec<Chunk> = vec![];
        let entry = make_entry(outline.clone(), chunks);
        let key = CacheKey::from_bytes(b"fn foo() {}");

        cache.put(&key, &entry).expect("put");
        let got = cache.get(&key).expect("get").expect("entry present");
        assert_eq!(
            got.outline.language.as_str(),
            "rust",
            "cached language must round-trip"
        );
    }

    /// T9-6: simulate 50-edit session — cache hit ratio must be ≥ 0.9.
    ///
    /// Writes one entry then performs 50 gets (49 cache hits out of 50 total
    /// calls after the first put). With 1 miss (first get before put) and
    /// 49 hits: ratio = 49/50 = 0.98 ≥ 0.9.
    #[test]
    fn test_cache_hit_ratio_simulated_session() {
        use crate::cache::{CacheKey, DiskCache, make_entry};
        use crate::types::{Chunk, LanguageId, Outline};
        use tempfile::TempDir;

        let tmp = TempDir::new().expect("tempdir");
        let cache = DiskCache::with_default_cap(tmp.path().to_path_buf());

        let key = CacheKey::from_bytes(b"session_file_content");
        let entry = make_entry(
            Outline {
                language: LanguageId::new("rust"),
                symbols: vec![],
            },
            Vec::<Chunk>::new(),
        );

        let total = 50usize;
        let mut hits = 0usize;

        for i in 0..total {
            if i == 1 {
                // Write after first miss.
                cache.put(&key, &entry).expect("put");
            }
            if cache.get(&key).expect("get").is_some() {
                hits += 1;
            }
        }

        let ratio = hits as f64 / total as f64;
        assert!(
            ratio >= 0.9,
            "cache hit ratio {ratio:.2} must be ≥ 0.9 (hits={hits}/{total})"
        );
    }
}

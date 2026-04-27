//! `WebSearch` tool — search the web and return results.
//!
//! Matches Claude Code's `WebSearch` tool for competitive parity.
//! Uses DuckDuckGo HTML search (no API key required) to provide
//! web search results with titles, URLs, and snippets.

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::Deserialize;

const TIMEOUT_SECS: u64 = 15;
const DEFAULT_NUM_RESULTS: usize = 10;

#[derive(Deserialize)]
struct WebSearchInput {
    query: String,
    #[serde(default = "default_num_results")]
    num_results: usize,
}

fn default_num_results() -> usize {
    DEFAULT_NUM_RESULTS
}

/// `WebSearch` tool — search the web via DuckDuckGo HTML.
pub struct WebSearch;

fn make_result(call_id: ToolCallId, content: String, is_error: bool) -> ToolEvent {
    ToolEvent::Finished {
        call_id,
        result: ToolResult {
            call_id,
            is_error,
            output: serde_json::json!({ "content": content }),
        },
    }
}

fn extract_results(html: &str, max_results: usize) -> Vec<(String, String, String)> {
    let mut results = Vec::new();

    // DuckDuckGo HTML results are in <a class="result__a"> tags with
    // <a class="result__snippet"> for descriptions. We parse with simple
    // string scanning since we don't want an HTML parser dependency.
    let mut pos = 0;
    while results.len() < max_results {
        // Find next result link
        let link_marker = "class=\"result__a\"";
        let Some(link_start) = html[pos..].find(link_marker) else {
            break;
        };
        let link_start = pos + link_start;

        // Extract href
        let href_start = html[..link_start].rfind("href=\"").map(|i| i + 6);
        let href = if let Some(hs) = href_start {
            let href_end = html[hs..].find('"').map(|i| hs + i).unwrap_or(hs);
            html[hs..href_end].to_string()
        } else {
            String::new()
        };

        // Extract title (text inside the <a> tag)
        let tag_end = html[link_start..].find('>').map(|i| link_start + i + 1).unwrap_or(link_start);
        let close_a = html[tag_end..].find("</a>").map(|i| tag_end + i).unwrap_or(tag_end);
        let title = strip_tags(&html[tag_end..close_a]);

        // Extract snippet
        let snippet_marker = "class=\"result__snippet\"";
        let snippet = if let Some(snip_start) = html[close_a..].find(snippet_marker) {
            let snip_start = close_a + snip_start;
            let snip_tag_end = html[snip_start..].find('>').map(|i| snip_start + i + 1).unwrap_or(snip_start);
            let snip_close = html[snip_tag_end..].find("</").map(|i| snip_tag_end + i).unwrap_or(snip_tag_end);
            strip_tags(&html[snip_tag_end..snip_close])
        } else {
            String::new()
        };

        if !title.is_empty() && !href.is_empty() {
            // Decode DuckDuckGo redirect URLs
            let url = if href.contains("uddg=") {
                href.split("uddg=")
                    .nth(1)
                    .unwrap_or(&href)
                    .split('&')
                    .next()
                    .unwrap_or(&href)
                    .replace("%3A", ":")
                    .replace("%2F", "/")
                    .replace("%3F", "?")
                    .replace("%3D", "=")
                    .replace("%26", "&")
            } else {
                href
            };
            results.push((title.trim().to_string(), url, snippet.trim().to_string()));
        }

        pos = close_a + 1;
    }

    results
}

fn strip_tags(html: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(ch),
            _ => {}
        }
    }
    // Decode common HTML entities
    result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
}

#[async_trait]
impl Tool for WebSearch {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "WebSearch"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "WebSearch".into(),
            description:
                "Search the web for information. Returns titles, URLs, and snippets \
                 from search results. Use for finding current information, documentation, \
                 or research."
                    .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_WEB_SEARCH_SRC)
                .expect("SCHEMA_WEB_SEARCH_SRC must be valid JSON"),
        }
    }

    fn is_concurrency_safe(&self, _input: &serde_json::Value) -> bool {
        true
    }

    fn is_read_only(&self, _input: &serde_json::Value) -> bool {
        true
    }

    async fn run(
        &self,
        input: serde_json::Value,
        ctx: ToolCtx,
    ) -> HeliosResult<BoxStream<'static, ToolEvent>> {
        let call_id = ctx.call_id.unwrap_or_else(ToolCallId::new);
        let started = ToolEvent::Started { call_id };

        let parsed: WebSearchInput = serde_json::from_value(input).map_err(|e| {
            HeliosError::Tool(ToolError::SchemaInvalid {
                detail: e.to_string(),
            })
        })?;

        let query = parsed.query;
        let max_results = parsed.num_results.min(20);

        let client = match reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(TIMEOUT_SECS))
            .redirect(reqwest::redirect::Policy::limited(5))
            .user_agent("Mozilla/5.0 (compatible; Helios-Studio/0.1)")
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                let finished = make_result(
                    call_id,
                    format!("Failed to create HTTP client: {e}"),
                    true,
                );
                return Ok(Box::pin(stream::iter(vec![started, finished])));
            }
        };

        let encoded_query = query.replace(' ', "+");
        let url = format!("https://html.duckduckgo.com/html/?q={encoded_query}");

        let response = match client.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                let msg = if e.is_timeout() {
                    format!("Search timed out for \"{query}\"")
                } else {
                    format!("Search failed for \"{query}\": {e}")
                };
                let finished = make_result(call_id, msg, true);
                return Ok(Box::pin(stream::iter(vec![started, finished])));
            }
        };

        let html = match response.text().await {
            Ok(t) => t,
            Err(e) => {
                let finished = make_result(
                    call_id,
                    format!("Failed to read search results: {e}"),
                    true,
                );
                return Ok(Box::pin(stream::iter(vec![started, finished])));
            }
        };

        let results = extract_results(&html, max_results);

        let mut output = format!("Search results for \"{query}\":\n\n");
        if results.is_empty() {
            output.push_str("No results found.");
        } else {
            for (i, (title, url, snippet)) in results.iter().enumerate() {
                output.push_str(&format!("{}. {}\n   {}\n", i + 1, title, url));
                if !snippet.is_empty() {
                    output.push_str(&format!("   {}\n", snippet));
                }
                output.push('\n');
            }
        }

        let finished = make_result(call_id, output, false);
        Ok(Box::pin(stream::iter(vec![started, finished])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schema_parses() {
        let tool = WebSearch;
        let schema = tool.schema();
        assert_eq!(schema.name, "WebSearch");
    }

    #[test]
    fn test_name() {
        assert_eq!(WebSearch.name(), "WebSearch");
    }

    #[test]
    fn test_is_read_only() {
        assert!(WebSearch.is_read_only(&serde_json::json!({})));
    }

    #[test]
    fn test_strip_tags() {
        assert_eq!(strip_tags("<b>hello</b> world"), "hello world");
        assert_eq!(strip_tags("no tags here"), "no tags here");
        assert_eq!(strip_tags("&amp; &lt; &gt;"), "& < >");
    }

    #[test]
    fn test_extract_results_empty_html() {
        let results = extract_results("<html><body>no results</body></html>", 10);
        assert!(results.is_empty());
    }
}

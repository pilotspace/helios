//! `WebSearch` tool — search the web and return structured results.
//!
//! Matches Claude Code's `WebSearch` tool for competitive parity.
//! Uses Tavily Search API (structured JSON results with relevance scoring)
//! when `TAVILY_API_KEY` is set, falls back to `DuckDuckGo` HTML scraping.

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

/// `WebSearch` tool — search the web via Tavily API or `DuckDuckGo` fallback.
pub struct WebSearch;

#[allow(clippy::needless_pass_by_value)]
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

// ---------------------------------------------------------------------------
// Tavily API response types
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct TavilyResponse {
    results: Vec<TavilyResult>,
    #[serde(default)]
    answer: Option<String>,
}

#[derive(Deserialize)]
struct TavilyResult {
    title: String,
    url: String,
    content: String,
    #[serde(default)]
    #[allow(dead_code)]
    score: f64,
}

async fn search_tavily(
    client: &reqwest::Client,
    api_key: &str,
    query: &str,
    max_results: usize,
) -> Result<String, String> {
    let body = serde_json::json!({
        "api_key": api_key,
        "query": query,
        "max_results": max_results,
        "include_answer": true,
        "search_depth": "basic",
    });

    let resp = client
        .post("https://api.tavily.com/search")
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                format!("Tavily search timed out for \"{query}\"")
            } else {
                format!("Tavily search failed: {e}")
            }
        })?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Tavily API error {status}: {body}"));
    }

    let tavily: TavilyResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Tavily response: {e}"))?;

    let mut output = format!("Search results for \"{query}\":\n\n");

    #[allow(clippy::collapsible_if)]
    if let Some(answer) = &tavily.answer {
        if !answer.is_empty() {
            output.push_str("**Summary:** ");
            output.push_str(answer);
            output.push_str("\n\n");
        }
    }

    if tavily.results.is_empty() {
        output.push_str("No results found.");
    } else {
        for (i, r) in tavily.results.iter().enumerate() {
            use std::fmt::Write as _;
            let _ = write!(output, "{}. {}\n   {}\n", i + 1, r.title, r.url);
            if !r.content.is_empty() {
                let snippet = if r.content.len() > 300 {
                    format!("{}...", &r.content[..297])
                } else {
                    r.content.clone()
                };
                output.push_str("   ");
                output.push_str(&snippet);
                output.push('\n');
            }
            output.push('\n');
        }
    }

    Ok(output)
}

// ---------------------------------------------------------------------------
// DuckDuckGo HTML fallback
// ---------------------------------------------------------------------------

fn extract_ddg_results(html: &str, max_results: usize) -> Vec<(String, String, String)> {
    let mut results = Vec::new();
    let mut pos = 0;

    while results.len() < max_results {
        let link_marker = "class=\"result__a\"";
        let Some(link_start) = html[pos..].find(link_marker) else {
            break;
        };
        let link_start = pos + link_start;

        let href_start = html[..link_start].rfind("href=\"").map(|i| i + 6);
        let href = if let Some(hs) = href_start {
            let href_end = html[hs..].find('"').map_or(hs, |i| hs + i);
            html[hs..href_end].to_string()
        } else {
            String::new()
        };

        let tag_end = html[link_start..]
            .find('>')
            .map_or(link_start, |i| link_start + i + 1);
        let close_a = html[tag_end..]
            .find("</a>")
            .map_or(tag_end, |i| tag_end + i);
        let title = strip_tags(&html[tag_end..close_a]);

        let snippet_marker = "class=\"result__snippet\"";
        let snippet = if let Some(snip_start) = html[close_a..].find(snippet_marker) {
            let snip_start = close_a + snip_start;
            let snip_tag_end = html[snip_start..]
                .find('>')
                .map_or(snip_start, |i| snip_start + i + 1);
            let snip_close = html[snip_tag_end..]
                .find("</")
                .map_or(snip_tag_end, |i| snip_tag_end + i);
            strip_tags(&html[snip_tag_end..snip_close])
        } else {
            String::new()
        };

        if !title.is_empty() && !href.is_empty() {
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

async fn search_ddg(
    client: &reqwest::Client,
    query: &str,
    max_results: usize,
) -> Result<String, String> {
    let encoded_query = query.replace(' ', "+");
    let url = format!("https://html.duckduckgo.com/html/?q={encoded_query}");

    let html = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("DuckDuckGo search failed: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read search results: {e}"))?;

    let results = extract_ddg_results(&html, max_results);

    let mut output = format!("Search results for \"{query}\":\n\n");
    if results.is_empty() {
        output.push_str("No results found.");
    } else {
        use std::fmt::Write as _;
        for (i, (title, url, snippet)) in results.iter().enumerate() {
            let _ = write!(output, "{}. {}\n   {}\n", i + 1, title, url);
            if !snippet.is_empty() {
                output.push_str("   ");
                output.push_str(snippet);
                output.push('\n');
            }
            output.push('\n');
        }
    }

    Ok(output)
}

fn strip_tags(html: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(ch),
            _ => {},
        }
    }
    result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
}

// ---------------------------------------------------------------------------
// Tool implementation
// ---------------------------------------------------------------------------

#[async_trait]
impl Tool for WebSearch {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "WebSearch"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "WebSearch".into(),
            description: "Search the web for information. Returns titles, URLs, and snippets \
                 from search results. Uses Tavily API when TAVILY_API_KEY is set, \
                 otherwise falls back to DuckDuckGo."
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
        let call_id = ctx.call_id.unwrap_or_default();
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
                let finished =
                    make_result(call_id, format!("Failed to create HTTP client: {e}"), true);
                return Ok(Box::pin(stream::iter(vec![started, finished])));
            },
        };

        // Try Tavily first if API key is available, fall back to DuckDuckGo
        let tavily_key = std::env::var("TAVILY_API_KEY").ok();

        let search_result = if let Some(key) = &tavily_key {
            match search_tavily(&client, key, &query, max_results).await {
                Ok(output) => Ok(output),
                Err(e) => {
                    tracing::warn!(
                        target: "helios-tools::web_search",
                        "Tavily search failed, falling back to DuckDuckGo: {e}"
                    );
                    search_ddg(&client, &query, max_results).await
                },
            }
        } else {
            search_ddg(&client, &query, max_results).await
        };

        let finished = match search_result {
            Ok(output) => make_result(call_id, output, false),
            Err(e) => make_result(call_id, e, true),
        };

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
    fn test_extract_ddg_results_empty_html() {
        let results = extract_ddg_results("<html><body>no results</body></html>", 10);
        assert!(results.is_empty());
    }

    /// Live Tavily API test — run with:
    /// ```sh
    /// TAVILY_API_KEY=<your-key> cargo test -p helios-tools -- test_tavily_live --ignored --nocapture
    /// ```
    #[tokio::test]
    #[ignore]
    async fn test_tavily_live() {
        let key = std::env::var("TAVILY_API_KEY").expect("TAVILY_API_KEY must be set");
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap();
        let result = search_tavily(&client, &key, "Rust programming language", 3).await;
        assert!(result.is_ok(), "Tavily search should succeed: {result:?}");
        let output = result.unwrap();
        println!("{output}");
        assert!(output.contains("Rust"), "Results should mention Rust");
        assert!(output.contains("http"), "Results should contain URLs");
    }
}

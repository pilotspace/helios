//! `WebFetch` tool — fetch a URL and return its text content.
//!
//! Matches Claude Code's `WebFetch` tool for competitive parity.
//! Fetches the URL via HTTP GET, extracts text content, and returns
//! it truncated to a reasonable size for LLM context.

use async_trait::async_trait;
use futures::stream::{self, BoxStream};
use helios_core::error::{HeliosError, HeliosResult, ToolError};
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::Tool;
use serde::Deserialize;

const MAX_RESPONSE_BYTES: usize = 512_000;
const MAX_RESPONSE_CHARS: usize = 100_000;
const TIMEOUT_SECS: u64 = 30;

#[derive(Deserialize)]
struct WebFetchInput {
    url: String,
    #[serde(default = "default_max_chars")]
    max_length: usize,
}

fn default_max_chars() -> usize {
    MAX_RESPONSE_CHARS
}

/// `WebFetch` tool — HTTP GET a URL, return text content.
pub struct WebFetch;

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

#[async_trait]
impl Tool for WebFetch {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "WebFetch"
    }

    fn schema(&self) -> ToolSchema {
        ToolSchema {
            name: "WebFetch".into(),
            description:
                "Fetch a URL and return its text content. Supports HTTP/HTTPS. \
                 Returns the response body as text, truncated to max_length characters."
                    .into(),
            input_schema: serde_json::from_str(crate::schema::SCHEMA_WEB_FETCH_SRC)
                .expect("SCHEMA_WEB_FETCH_SRC must be valid JSON"),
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

        let parsed: WebFetchInput = serde_json::from_value(input).map_err(|e| {
            HeliosError::Tool(ToolError::SchemaInvalid {
                detail: e.to_string(),
            })
        })?;

        let url = parsed.url;
        let max_len = parsed.max_length.min(MAX_RESPONSE_CHARS);

        if !url.starts_with("http://") && !url.starts_with("https://") {
            let finished = make_result(
                call_id,
                "Error: URL must start with http:// or https://".into(),
                true,
            );
            return Ok(Box::pin(stream::iter(vec![started, finished])));
        }

        let client = match reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(TIMEOUT_SECS))
            .redirect(reqwest::redirect::Policy::limited(5))
            .user_agent("Helios-Studio/0.1")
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

        let response = match client.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                let msg = if e.is_timeout() {
                    format!("Timeout fetching {url} (>{TIMEOUT_SECS}s)")
                } else if e.is_connect() {
                    format!("Connection failed for {url}: {e}")
                } else {
                    format!("HTTP error fetching {url}: {e}")
                };
                let finished = make_result(call_id, msg, true);
                return Ok(Box::pin(stream::iter(vec![started, finished])));
            }
        };

        let status = response.status();
        if !status.is_success() {
            let msg = format!("HTTP {status} for {url}");
            let finished = make_result(call_id, msg, true);
            return Ok(Box::pin(stream::iter(vec![started, finished])));
        }

        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let bytes = match response.bytes().await {
            Ok(b) => b,
            Err(e) => {
                let finished = make_result(
                    call_id,
                    format!("Failed to read response body: {e}"),
                    true,
                );
                return Ok(Box::pin(stream::iter(vec![started, finished])));
            }
        };

        let truncated_bytes = if bytes.len() > MAX_RESPONSE_BYTES {
            &bytes[..MAX_RESPONSE_BYTES]
        } else {
            &bytes[..]
        };

        let text = String::from_utf8_lossy(truncated_bytes);
        let body = if text.len() > max_len {
            format!("{}\n\n[truncated at {} chars]", &text[..max_len], max_len)
        } else {
            text.into_owned()
        };

        let result = format!(
            "URL: {url}\nContent-Type: {content_type}\nSize: {} bytes\n\n{body}",
            bytes.len()
        );

        let finished = make_result(call_id, result, false);
        Ok(Box::pin(stream::iter(vec![started, finished])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schema_parses() {
        let tool = WebFetch;
        let schema = tool.schema();
        assert_eq!(schema.name, "WebFetch");
    }

    #[test]
    fn test_name() {
        assert_eq!(WebFetch.name(), "WebFetch");
    }

    #[test]
    fn test_is_read_only() {
        assert!(WebFetch.is_read_only(&serde_json::json!({})));
    }
}

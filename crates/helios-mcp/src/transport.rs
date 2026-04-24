//! Transport construction helpers.
//!
//! `rmcp` 1.5 exposes `StreamableHttpClientTransport::from_uri` which
//! builds its own internally-versioned `reqwest::Client`. Because the
//! workspace pins `reqwest = "0.12"` and rmcp pulls in `reqwest = "0.13"`,
//! we cannot feed the workspace reqwest into rmcp without a dep-conflict
//! error. For v0.1.0-alpha MCP support we therefore rely on rmcp's default
//! client for HTTP transport and defer custom-header injection — see
//! `DEFERRED.md`.

use rmcp::model::ClientInfo;

const HELIOS_CLIENT_NAME: &str = "helios";
const HELIOS_CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Build the `ClientInfo` Helios advertises to every MCP server.
///
/// `ClientInfo` and `Implementation` are `#[non_exhaustive]` in rmcp 1.5 —
/// we start from `Default::default()` and mutate the two fields we want
/// Helios to carry (name + version).
#[must_use]
pub fn build_client_info() -> ClientInfo {
    let mut info = ClientInfo::default();
    info.client_info.name = HELIOS_CLIENT_NAME.to_string();
    info.client_info.version = HELIOS_CLIENT_VERSION.to_string();
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_info_carries_helios_name_and_version() {
        let info = build_client_info();
        assert_eq!(info.client_info.name, "helios");
        assert_eq!(info.client_info.version, env!("CARGO_PKG_VERSION"));
    }
}

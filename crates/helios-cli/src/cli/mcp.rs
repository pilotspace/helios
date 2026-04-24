//! `helios mcp <action>` subcommand dispatch.

use std::collections::BTreeMap;
use std::path::PathBuf;

use helios_core::error::{HeliosError, HeliosResult, ModelError};
use helios_mcp::{HttpTransport, McpClient, McpServerConfig, StdioTransport, Transport};

use super::McpCmd;
use crate::config::{LoadOpts, load_settings};

/// Entry point — dispatch to the per-action helper.
pub async fn run_action(cmd: McpCmd) -> HeliosResult<()> {
    match cmd {
        McpCmd::List => cmd_list().await,
        McpCmd::Add { name, stdio, http } => cmd_add(name, stdio, http).await,
        McpCmd::Remove { name } => cmd_remove(name).await,
        McpCmd::Test { name } => cmd_test(name).await,
    }
}

async fn cmd_list() -> HeliosResult<()> {
    let settings = load_settings(LoadOpts::default())?;
    if settings.mcp_servers.is_empty() {
        println!("(no MCP servers configured)");
        return Ok(());
    }
    println!("{:<20} {:<10} {:<8} DETAIL", "NAME", "TRANSPORT", "STATUS");
    for srv in &settings.mcp_servers {
        let (transport, detail) = match &srv.transport {
            Transport::Stdio(s) => ("stdio", format!("{} {}", s.command, s.args.join(" "))),
            Transport::Http(h) => ("http", h.url.clone()),
            Transport::Ws => ("ws", "(unsupported)".into()),
        };
        let status = if srv.disable { "disabled" } else { "enabled" };
        println!(
            "{:<20} {:<10} {:<8} {}",
            srv.name, transport, status, detail
        );
    }
    Ok(())
}

async fn cmd_add(
    name: String,
    stdio: Option<Vec<String>>,
    http: Option<String>,
) -> HeliosResult<()> {
    let transport = match (stdio, http) {
        (Some(cmdv), None) => {
            let mut iter = cmdv.into_iter();
            let command = iter.next().ok_or_else(|| {
                HeliosError::Model(ModelError(
                    "--stdio requires at least one positional (command)".into(),
                ))
            })?;
            let args: Vec<String> = iter.collect();
            Transport::Stdio(StdioTransport {
                command,
                args,
                env: BTreeMap::new(),
                cwd: None,
            })
        },
        (None, Some(url)) => Transport::Http(HttpTransport {
            url,
            headers: BTreeMap::new(),
            oauth: None,
        }),
        (Some(_), Some(_)) | (None, None) => {
            return Err(HeliosError::Model(ModelError(
                "exactly one of --stdio or --http is required".into(),
            )));
        },
    };
    let cfg = McpServerConfig {
        name: name.clone(),
        transport,
        disable: false,
        timeout_ms: None,
        concurrency_safe: false,
    };

    // Append to .helios/settings.json (project layer).
    let cwd = std::env::current_dir().map_err(HeliosError::from)?;
    let dir = cwd.join(".helios");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(HeliosError::from)?;
    let path = dir.join("settings.json");
    let mut current: serde_json::Value = if path.exists() {
        let raw = tokio::fs::read_to_string(&path)
            .await
            .map_err(HeliosError::from)?;
        serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };
    let obj = current.as_object_mut().ok_or_else(|| {
        HeliosError::Model(ModelError("settings.json root must be object".into()))
    })?;
    let arr = obj
        .entry("mcp_servers".to_string())
        .or_insert_with(|| serde_json::Value::Array(vec![]));
    let array = arr
        .as_array_mut()
        .ok_or_else(|| HeliosError::Model(ModelError("mcp_servers must be an array".into())))?;
    // Reject duplicates by name.
    if array
        .iter()
        .any(|v| v.get("name").and_then(|n| n.as_str()) == Some(&name))
    {
        return Err(HeliosError::Model(ModelError(format!(
            "MCP server `{name}` already exists in {}",
            path.display()
        ))));
    }
    array.push(
        serde_json::to_value(&cfg)
            .map_err(|e| HeliosError::Model(ModelError(format!("serialize mcp config: {e}"))))?,
    );

    write_pretty(&path, &current).await?;
    println!("added MCP server `{name}` to {}", path.display());
    Ok(())
}

async fn cmd_remove(name: String) -> HeliosResult<()> {
    let path = resolve_project_settings()?;
    if !path.exists() {
        return Err(HeliosError::Model(ModelError(format!(
            "{} does not exist",
            path.display()
        ))));
    }
    let raw = tokio::fs::read_to_string(&path)
        .await
        .map_err(HeliosError::from)?;
    let mut current: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| HeliosError::Model(ModelError(format!("parse settings.json: {e}"))))?;
    let mut removed = false;
    if let Some(arr) = current
        .get_mut("mcp_servers")
        .and_then(|v| v.as_array_mut())
    {
        let before = arr.len();
        arr.retain(|v| v.get("name").and_then(|n| n.as_str()) != Some(&name));
        removed = arr.len() != before;
    }
    if !removed {
        return Err(HeliosError::Model(ModelError(format!(
            "MCP server `{name}` not found in {}",
            path.display()
        ))));
    }
    write_pretty(&path, &current).await?;
    println!("removed MCP server `{name}`");
    Ok(())
}

async fn cmd_test(name: String) -> HeliosResult<()> {
    let settings = load_settings(LoadOpts::default())?;
    let cfg = settings
        .mcp_servers
        .into_iter()
        .find(|s| s.name == name)
        .ok_or_else(|| {
            HeliosError::Model(ModelError(format!("MCP server `{name}` not configured")))
        })?;

    let client = McpClient::new(cfg);
    println!("connecting to `{}`...", client.name());
    client
        .connect()
        .await
        .map_err(|e| HeliosError::Model(ModelError(format!("connect: {e}"))))?;
    let tools = client
        .list_tools()
        .await
        .map_err(|e| HeliosError::Model(ModelError(format!("list_tools: {e}"))))?;
    println!(
        "server `{}` advertises {} tool(s):",
        client.name(),
        tools.len()
    );
    for t in &tools {
        println!("  - {} : {}", t.name, t.description);
    }
    client.shutdown().await;
    Ok(())
}

fn resolve_project_settings() -> HeliosResult<PathBuf> {
    let cwd = std::env::current_dir().map_err(HeliosError::from)?;
    Ok(cwd.join(".helios").join("settings.json"))
}

async fn write_pretty(path: &PathBuf, value: &serde_json::Value) -> HeliosResult<()> {
    let pretty = serde_json::to_string_pretty(value)
        .map_err(|e| HeliosError::Model(ModelError(format!("serialize settings: {e}"))))?;
    tokio::fs::write(path, pretty)
        .await
        .map_err(HeliosError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn add_then_remove_via_cwd_override() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let prev = std::env::current_dir().expect("cwd");
        std::env::set_current_dir(tmp.path()).expect("chdir");

        let r = cmd_add(
            "git".into(),
            Some(vec!["uvx".into(), "mcp-server-git".into()]),
            None,
        )
        .await;
        assert!(r.is_ok(), "add: {r:?}");

        // Attempt to add again → error.
        let dup = cmd_add("git".into(), Some(vec!["uvx".into()]), None).await;
        assert!(dup.is_err(), "duplicate add must error");

        let rm = cmd_remove("git".into()).await;
        assert!(rm.is_ok(), "remove: {rm:?}");

        // Second remove → error.
        let rm2 = cmd_remove("git".into()).await;
        assert!(rm2.is_err(), "second remove must error");

        std::env::set_current_dir(prev).ok();
    }
}

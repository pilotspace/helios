#![warn(missing_docs)]
//! Helios Studio -- Tauri 2 desktop application.

mod error;

/// Run the Tauri application.
///
/// Initialises the Tauri runtime with registered plugins and IPC handlers.
/// Returns an error if the webview runtime fails to start.
///
/// # Errors
///
/// Returns [`tauri::Error`] on fatal start-up failure (e.g. missing webview
/// runtime, capability parse error).
pub fn run() -> Result<(), tauri::Error> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
}

/// Temporary greeting command for IPC validation.
/// Replaced in Plan 02-02 with real IPC commands.
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! Helios Studio is alive.", name)
}

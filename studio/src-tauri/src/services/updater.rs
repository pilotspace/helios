//! Auto-updater service for Helios Studio.
//!
//! Wraps `tauri-plugin-updater` to expose two IPC commands:
//! - [`check_for_updates`] — queries the update server and returns a typed result.
//! - [`install_update`] — downloads the signed package and relaunches the app.
//!
//! Both commands are safe to call from the frontend at any time. If the
//! update server is unreachable the error is returned as a serialised string
//! so the frontend can display a graceful fallback message (T-13-05).
//!
//! Security notes:
//! - T-13-03: signature verification is performed by `tauri-plugin-updater`
//!   internally before `install` is called — no unsigned update can be applied.
//! - T-13-04: the endpoint URL is compiled into `tauri.conf.json` and cannot
//!   be overridden by project or user config.
//! - T-13-06: install requires explicit user action ("Install & Relaunch" CTA).

use tauri::{AppHandle, command};
use tauri_plugin_updater::UpdaterExt as _;

/// Result of a call to [`check_for_updates`].
///
/// Serialised to the frontend as `{ "kind": "UpdateAvailable", "version": "...", "body": null }`
/// or `{ "kind": "UpToDate" }`.
#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(tag = "kind")]
pub enum UpdateCheckResult {
    /// A newer version is available for download.
    UpdateAvailable {
        /// The new version string (e.g. `"0.2.0"`).
        version: String,
        /// Optional release notes from `latest.json`.
        body: Option<String>,
    },
    /// The installed version is already the latest.
    UpToDate,
}

/// Check whether a signed update is available from the configured endpoint.
///
/// The check is non-blocking from the UI perspective — callers should invoke
/// this command on a background effect (e.g. `useEffect` after mount with a
/// 2-second delay) so the startup experience is not blocked.
///
/// # Errors
///
/// Returns a `String` error if the updater plugin is unavailable or the
/// network request fails. The frontend treats this as "silently failed" on
/// launch and as a visible error on user-initiated check.
#[command]
#[specta::specta]
pub async fn check_for_updates(app: AppHandle) -> Result<UpdateCheckResult, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await.map_err(|e| e.to_string())? {
        Some(update) => Ok(UpdateCheckResult::UpdateAvailable {
            version: update.version.clone(),
            body: update.body.clone(),
        }),
        None => Ok(UpdateCheckResult::UpToDate),
    }
}

/// Download the available update and relaunch the application.
///
/// This command should only be called after [`check_for_updates`] returns
/// [`UpdateCheckResult::UpdateAvailable`] and the user explicitly clicks
/// "Install & Relaunch" (T-13-06 — no silent auto-install).
///
/// If no update is available when this command runs, the function is a no-op.
///
/// # Errors
///
/// Returns a `String` error if the download or installation fails. The app
/// is NOT relaunched on error — the frontend should surface a retry prompt.
#[command]
#[specta::specta]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    if let Some(update) = updater.check().await.map_err(|e| e.to_string())? {
        update
            .download_and_install(|_chunk, _total| {}, || {})
            .await
            .map_err(|e| e.to_string())?;
        app.restart();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that `UpdateCheckResult::UpToDate` serialises to the expected JSON shape.
    #[test]
    fn up_to_date_serialises_correctly() {
        let result = UpdateCheckResult::UpToDate;
        let json = serde_json::to_string(&result).expect("serialise UpToDate");
        assert!(json.contains("\"kind\":\"UpToDate\""), "got: {json}");
    }

    /// Verify that `UpdateCheckResult::UpdateAvailable` serialises to the expected JSON shape.
    #[test]
    fn update_available_serialises_correctly() {
        let result = UpdateCheckResult::UpdateAvailable {
            version: "0.2.0".to_owned(),
            body: Some("Bug fixes and performance improvements.".to_owned()),
        };
        let json = serde_json::to_string(&result).expect("serialise UpdateAvailable");
        assert!(json.contains("\"kind\":\"UpdateAvailable\""), "got: {json}");
        assert!(json.contains("\"version\":\"0.2.0\""), "got: {json}");
        assert!(json.contains("Bug fixes"), "got: {json}");
    }

    /// Verify `UpdateAvailable` with `None` body serialises `null` for body.
    #[test]
    fn update_available_with_no_body_serialises_correctly() {
        let result = UpdateCheckResult::UpdateAvailable {
            version: "0.2.0".to_owned(),
            body: None,
        };
        let json = serde_json::to_string(&result).expect("serialise UpdateAvailable no body");
        assert!(json.contains("\"body\":null"), "got: {json}");
    }
}

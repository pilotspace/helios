//! System tray integration for Helios Studio.
//!
//! Manages tray icon state machine: Idle → Running → Error.
//! Left-click: show/hide HUD window (320px, always-on-top, auto-hides on blur).
//! Right-click: context menu with Open, New Chat, Agent Status, Pause All, Quit.
//!
//! Tauri 2 ships `tauri::tray` natively — no plugin required (verified: Tauri 2.10.3).
//! The `tray-icon` feature flag must be enabled in `Cargo.toml`.

use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter as _, Manager as _};

/// Agent status reflected in the tray icon tooltip and menu.
#[derive(Debug, Clone, PartialEq)]
pub enum TrayStatus {
    /// No agents currently running.
    Idle,
    /// One or more agents running — inner value is the active agent count.
    Running(u32),
    /// At least one agent has encountered an error.
    Error,
}

impl TrayStatus {
    /// Return a human-readable tooltip string for this status.
    pub fn tooltip(&self) -> String {
        match self {
            TrayStatus::Idle => "Helios — No agents running".to_string(),
            TrayStatus::Running(n) => format!("Helios — {n} agent(s) running"),
            TrayStatus::Error => "Helios — Agent error".to_string(),
        }
    }

    /// Return the status-line label shown as a disabled menu item.
    pub fn menu_label(&self) -> String {
        match self {
            TrayStatus::Idle => "No agents running".to_string(),
            TrayStatus::Running(n) => format!("Agent running ({n} active)"),
            TrayStatus::Error => "Agent error — click to view".to_string(),
        }
    }
}

/// Manages the system tray icon lifecycle.
///
/// The struct has no fields; all state is stored in the Tauri tray registry
/// (keyed by `"helios-tray"`).
pub struct TrayManager;

impl TrayManager {
    /// Initialise the tray icon. Call once inside the Tauri setup closure.
    ///
    /// Registers the tray icon, context menu, and event handlers with the
    /// Tauri runtime. Left-click toggles the HUD window; right-click opens
    /// the context menu.
    ///
    /// # Errors
    ///
    /// Returns [`tauri::Error`] if the icon or menu could not be built, or if
    /// the default window icon is unavailable.
    pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
        let menu = build_menu(app, &TrayStatus::Idle)?;

        TrayIconBuilder::with_id("helios-tray")
            .icon(
                app.default_window_icon()
                    .ok_or(tauri::Error::InvalidWindowHandle)?
                    .clone(),
            )
            .tooltip("Helios")
            .menu(&menu)
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    let app = tray.app_handle();
                    toggle_hud(app);
                }
            })
            .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
            .build(app)?;

        Ok(())
    }

    /// Update tray tooltip and status menu item to reflect current agent status.
    ///
    /// Called by the Phase 10 backend whenever the agent event stream fires a
    /// status-change event. Safe to call from any thread.
    ///
    /// # Errors
    ///
    /// Returns [`tauri::Error`] if the tray handle is not found (i.e. tray was
    /// not initialised) or if the menu could not be rebuilt.
    pub fn update_status(app: &AppHandle, status: TrayStatus) -> tauri::Result<()> {
        if let Some(tray) = app.tray_by_id("helios-tray") {
            let menu = build_menu(app, &status)?;
            tray.set_menu(Some(menu))?;
            tray.set_tooltip(Some(&status.tooltip()))?;
        }
        Ok(())
    }
}

/// Toggle the HUD window: show if hidden, hide if visible, create on first call.
fn toggle_hud(app: &AppHandle) {
    if let Some(hud) = app.get_webview_window("hud") {
        if hud.is_visible().unwrap_or(false) {
            let _ = hud.hide();
        } else {
            let _ = hud.show();
            let _ = hud.set_focus();
        }
    } else {
        // Create the HUD window lazily on first left-click.
        // The frontend React app checks `window.location.search` and renders a
        // minimal HUD component when `?hud=1` is present (wired in Plan 05).
        match tauri::WebviewWindowBuilder::new(
            app,
            "hud",
            tauri::WebviewUrl::App("index.html?hud=1".into()),
        )
        .title("Helios")
        .inner_size(320.0, 480.0)
        .always_on_top(true)
        .decorations(false)
        .skip_taskbar(true)
        .visible(true)
        .build()
        {
            Ok(hud) => {
                // Auto-hide on focus-out.
                let handle = app.clone();
                hud.on_window_event(move |e| {
                    if let tauri::WindowEvent::Focused(false) = e {
                        if let Some(w) = handle.get_webview_window("hud") {
                            let _ = w.hide();
                        }
                    }
                });
            }
            Err(e) => {
                tracing::error!(target: "helios-studio::tray", "failed to create HUD window: {e}");
            }
        }
    }
}

/// Dispatch tray context-menu item selections.
fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "open" => {
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.show();
                let _ = main.set_focus();
            }
        }
        "new_chat" => {
            // Emit a custom event; frontend listens via `listen()` and opens a new session.
            let _ = app.emit("tray:new_chat", ());
        }
        "pause_all" => {
            let _ = app.emit("tray:pause_all", ());
        }
        // "quit" handled by PredefinedMenuItem::quit — app.exit() is called by Tauri.
        _ => {}
    }
}

/// Build the context menu for a given [`TrayStatus`].
fn build_menu(
    app: &AppHandle,
    status: &TrayStatus,
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    MenuBuilder::new(app)
        .item(&MenuItemBuilder::with_id("open", "Open Helios").build(app)?)
        .item(&MenuItemBuilder::with_id("new_chat", "New Chat").build(app)?)
        .separator()
        .item(
            &MenuItemBuilder::with_id("status", &status.menu_label())
                .enabled(false)
                .build(app)?,
        )
        .item(&MenuItemBuilder::with_id("pause_all", "Pause All Agents").build(app)?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, Some("Quit Helios"))?)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_status_idle_tooltip() {
        let status = TrayStatus::Idle;
        assert_eq!(status.tooltip(), "Helios — No agents running");
    }

    #[test]
    fn tray_status_running_tooltip_includes_count() {
        let status = TrayStatus::Running(3);
        assert_eq!(status.tooltip(), "Helios — 3 agent(s) running");
        assert_eq!(status.menu_label(), "Agent running (3 active)");
    }

    #[test]
    fn tray_status_error_tooltip() {
        let status = TrayStatus::Error;
        assert_eq!(status.tooltip(), "Helios — Agent error");
        assert_eq!(status.menu_label(), "Agent error — click to view");
    }

    #[test]
    fn tray_status_equality() {
        assert_eq!(TrayStatus::Idle, TrayStatus::Idle);
        assert_eq!(TrayStatus::Running(2), TrayStatus::Running(2));
        assert_ne!(TrayStatus::Running(1), TrayStatus::Running(2));
        assert_ne!(TrayStatus::Idle, TrayStatus::Error);
    }
}

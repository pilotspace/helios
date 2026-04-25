/**
 * DetachWindow -- opens an artifact in a separate Tauri WebviewWindow.
 *
 * Exports a single async function `detachArtifact(artifactId, title)` that:
 * 1. Checks if a window with that label already exists (focuses it if so).
 * 2. Creates a new WebviewWindow pointing to `/artifact/{artifactId}` route.
 * 3. Logs errors but does not throw (fire-and-forget pattern).
 *
 * The detached window renders the same renderer component as the main pane.
 * T-07-20 mitigation: detached window uses the same Tauri capability scope;
 * URL is an internal route only, no additional permissions granted.
 *
 * @module
 */
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";

/**
 * Detach an artifact into a separate OS window.
 *
 * If a window for this artifact already exists, it is brought to focus.
 * Otherwise a new 800x600 window is created.
 *
 * @param artifactId - The artifact identifier (e.g. `art_...`).
 * @param title - Human-readable title for the window title bar.
 */
export async function detachArtifact(
  artifactId: string,
  title: string,
): Promise<void> {
  const label = `artifact-${artifactId.replace(/[^a-zA-Z0-9_-]/g, "_")}`;

  try {
    // Check if a window with this label already exists
    const existing = await WebviewWindow.getByLabel(label);
    if (existing) {
      await existing.setFocus();
      return;
    }
  } catch {
    // getByLabel may throw if no window found (depends on Tauri version)
    // Continue to create a new window
  }

  try {
    const webview = new WebviewWindow(label, {
      url: `/artifact/${artifactId}`,
      title: `${title} - Helios`,
      width: 800,
      height: 600,
      minWidth: 600,
      minHeight: 400,
      decorations: true,
    });

    // Log errors from the new window (fire-and-forget)
    webview.once("error", (e) => {
      console.error("[DetachWindow] Window error:", e);
    });
  } catch (err) {
    console.error("[DetachWindow] Failed to create window:", err);
  }
}

/**
 * ProjectPicker — full-screen dialog shown on launch when no project is open.
 *
 * Three sections:
 * 1. Open Folder — triggers Tauri folder dialog, then project_open IPC
 * 2. Create New — inline form with folder picker + name input
 * 3. Recent Projects — list from loadRecents with pin/remove actions
 *
 * Plus a "Scratch" button at the bottom for quick scratch workspaces.
 *
 * No Escape dismiss — a project is required to continue.
 * Keyboard: Tab cycles sections, Enter confirms, arrows navigate recents.
 *
 * Design: warm-dark tokens, 520px centered card on --bg-deep backdrop.
 */
import { useState, useEffect, useCallback } from "react";
import { Folder, FolderPlus, Clock, Sparkles } from "lucide-react";
import { open as tauriOpen } from "@tauri-apps/plugin-dialog";
import { useWorkspaceStore } from "@/stores/workspace-store";
import { RecentsList } from "./RecentsList";

export function ProjectPicker() {
  // Store selectors
  const recents = useWorkspaceStore((s) => s.recents);
  const isLoading = useWorkspaceStore((s) => s.isLoading);
  const error = useWorkspaceStore((s) => s.error);
  const openProject = useWorkspaceStore((s) => s.openProject);
  const createWorkspace = useWorkspaceStore((s) => s.createWorkspace);
  const createScratch = useWorkspaceStore((s) => s.createScratch);
  const loadRecents = useWorkspaceStore((s) => s.loadRecents);
  const pinRecent = useWorkspaceStore((s) => s.pinRecent);
  const unpinRecent = useWorkspaceStore((s) => s.unpinRecent);
  const removeRecent = useWorkspaceStore((s) => s.removeRecent);

  // Create form state
  const [showCreateForm, setShowCreateForm] = useState(false);
  const [createName, setCreateName] = useState("");
  const [createParent, setCreateParent] = useState("");
  const [createError, setCreateError] = useState<string | null>(null);

  // Load recents on mount
  useEffect(() => {
    void loadRecents();
  }, [loadRecents]);

  // Open folder dialog
  const handleOpenFolder = useCallback(async () => {
    const selected = await tauriOpen({
      directory: true,
      multiple: false,
      title: "Open Project Folder",
    });
    if (selected && typeof selected === "string") {
      await openProject(selected);
    }
  }, [openProject]);

  // Create form: pick parent directory
  const handlePickParent = useCallback(async () => {
    const selected = await tauriOpen({
      directory: true,
      multiple: false,
      title: "Choose Parent Directory",
    });
    if (selected && typeof selected === "string") {
      setCreateParent(selected);
    }
  }, []);

  // Create form: submit
  const handleCreate = useCallback(async () => {
    setCreateError(null);
    if (!createName.trim()) {
      setCreateError("Name is required");
      return;
    }
    if (!createParent) {
      setCreateError("Please select a parent directory");
      return;
    }
    await createWorkspace(createParent, createName.trim());
  }, [createName, createParent, createWorkspace]);

  // Scratch workspace
  const handleScratch = useCallback(async () => {
    await createScratch();
  }, [createScratch]);

  return (
    <div
      role="dialog"
      aria-label="Project Picker"
      aria-modal="true"
      style={{
        position: "fixed",
        inset: 0,
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: "var(--bg-deep, #0F0E0D)",
        zIndex: 50,
      }}
    >
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          width: "520px",
          maxWidth: "90vw",
          maxHeight: "80vh",
          backgroundColor: "var(--bg-panel, #1A1816)",
          border: "1px solid var(--border-subtle, #2A2724)",
          borderRadius: "16px",
          overflow: "hidden",
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: "24px 24px 16px",
            borderBottom: "1px solid var(--border-subtle, #2A2724)",
          }}
        >
          <h1
            style={{
              margin: 0,
              fontSize: "24px",
              fontWeight: 600,
              letterSpacing: "-0.02em",
              color: "var(--fg-primary, #F5F1EB)",
              fontFamily: "var(--font-sans)",
            }}
          >
            Open a Project
          </h1>
          <p
            style={{
              margin: "8px 0 0",
              fontSize: "14px",
              color: "var(--fg-secondary, #A8A29A)",
              fontFamily: "var(--font-sans)",
            }}
          >
            Choose an existing project or create a new workspace.
          </p>
        </div>

        {/* Body — scrollable */}
        <div
          style={{
            flex: 1,
            overflowY: "auto",
            padding: "16px 24px",
            display: "flex",
            flexDirection: "column",
            gap: "16px",
          }}
        >
          {/* Error banner */}
          {error && (
            <div
              className="rounded-[8px] px-[12px] py-[10px] text-[13px]"
              style={{
                backgroundColor: "var(--error, #D96565)22",
                color: "var(--error, #D96565)",
                border: "1px solid var(--error, #D96565)44",
              }}
              role="alert"
            >
              {error}
            </div>
          )}

          {/* Open Folder */}
          <button
            type="button"
            aria-label="Open Folder"
            disabled={isLoading}
            onClick={() => void handleOpenFolder()}
            className="flex items-center gap-[12px] w-full px-[16px] py-[14px] rounded-[12px] text-left"
            style={{
              backgroundColor: "var(--bg-raised, #24211E)",
              border: "1px solid var(--border-subtle, #2A2724)",
              color: "var(--fg-primary, #F5F1EB)",
              cursor: isLoading ? "wait" : "pointer",
              transition: "border-color 150ms ease",
              fontFamily: "var(--font-sans)",
            }}
            onMouseEnter={(e) => {
              (e.currentTarget as HTMLButtonElement).style.borderColor =
                "var(--border-strong, #3A3633)";
            }}
            onMouseLeave={(e) => {
              (e.currentTarget as HTMLButtonElement).style.borderColor =
                "var(--border-subtle, #2A2724)";
            }}
          >
            <Folder size={20} style={{ color: "var(--accent, #E8833A)", flexShrink: 0 }} />
            <div className="flex flex-col">
              <span className="text-[15px] font-medium">Open Folder</span>
              <span
                className="text-[12px]"
                style={{ color: "var(--fg-tertiary, #6E6963)" }}
              >
                Browse to an existing project directory
              </span>
            </div>
          </button>

          {/* Create New */}
          {!showCreateForm ? (
            <button
              type="button"
              aria-label="Create New"
              disabled={isLoading}
              onClick={() => setShowCreateForm(true)}
              className="flex items-center gap-[12px] w-full px-[16px] py-[14px] rounded-[12px] text-left"
              style={{
                backgroundColor: "var(--bg-raised, #24211E)",
                border: "1px solid var(--border-subtle, #2A2724)",
                color: "var(--fg-primary, #F5F1EB)",
                cursor: isLoading ? "wait" : "pointer",
                transition: "border-color 150ms ease",
                fontFamily: "var(--font-sans)",
              }}
              onMouseEnter={(e) => {
                (e.currentTarget as HTMLButtonElement).style.borderColor =
                  "var(--border-strong, #3A3633)";
              }}
              onMouseLeave={(e) => {
                (e.currentTarget as HTMLButtonElement).style.borderColor =
                  "var(--border-subtle, #2A2724)";
              }}
            >
              <FolderPlus size={20} style={{ color: "var(--accent, #E8833A)", flexShrink: 0 }} />
              <div className="flex flex-col">
                <span className="text-[15px] font-medium">Create New</span>
                <span
                  className="text-[12px]"
                  style={{ color: "var(--fg-tertiary, #6E6963)" }}
                >
                  Create a new workspace directory
                </span>
              </div>
            </button>
          ) : (
            <div
              className="flex flex-col gap-[12px] px-[16px] py-[14px] rounded-[12px]"
              style={{
                backgroundColor: "var(--bg-raised, #24211E)",
                border: "1px solid var(--border-subtle, #2A2724)",
              }}
            >
              <div className="flex items-center gap-[8px]">
                <FolderPlus size={18} style={{ color: "var(--accent, #E8833A)", flexShrink: 0 }} />
                <span
                  className="text-[14px] font-medium"
                  style={{ color: "var(--fg-primary, #F5F1EB)" }}
                >
                  Create New Workspace
                </span>
              </div>

              {/* Parent directory picker */}
              <button
                type="button"
                onClick={() => void handlePickParent()}
                className="flex items-center gap-[8px] w-full px-[12px] py-[8px] rounded-[8px] text-[13px] text-left"
                style={{
                  backgroundColor: "var(--bg-deep, #0F0E0D)",
                  border: "1px solid var(--border-subtle, #2A2724)",
                  color: createParent
                    ? "var(--fg-primary, #F5F1EB)"
                    : "var(--fg-tertiary, #6E6963)",
                  cursor: "pointer",
                  fontFamily: "var(--font-mono)",
                }}
              >
                <Folder size={14} style={{ flexShrink: 0 }} />
                {createParent || "Choose parent directory..."}
              </button>

              {/* Name input */}
              <input
                type="text"
                placeholder="Workspace name"
                value={createName}
                onChange={(e) => {
                  setCreateName(e.target.value);
                  setCreateError(null);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleCreate();
                }}
                className="w-full px-[12px] py-[8px] rounded-[8px] text-[13px] outline-none"
                style={{
                  backgroundColor: "var(--bg-deep, #0F0E0D)",
                  border: "1px solid var(--border-subtle, #2A2724)",
                  color: "var(--fg-primary, #F5F1EB)",
                  fontFamily: "var(--font-sans)",
                }}
                aria-label="Workspace name"
              />

              {/* Validation error */}
              {createError && (
                <p
                  className="text-[12px] m-0"
                  style={{ color: "var(--error, #D96565)" }}
                  role="alert"
                >
                  {createError}
                </p>
              )}

              {/* Actions */}
              <div className="flex items-center gap-[8px] justify-end">
                <button
                  type="button"
                  onClick={() => {
                    setShowCreateForm(false);
                    setCreateName("");
                    setCreateParent("");
                    setCreateError(null);
                  }}
                  className="px-[12px] py-[6px] rounded-[6px] text-[13px]"
                  style={{
                    backgroundColor: "transparent",
                    border: "1px solid var(--border-subtle, #2A2724)",
                    color: "var(--fg-secondary, #A8A29A)",
                    cursor: "pointer",
                  }}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  aria-label="Create"
                  disabled={isLoading}
                  onClick={() => void handleCreate()}
                  className="px-[12px] py-[6px] rounded-[6px] text-[13px] font-medium"
                  style={{
                    backgroundColor: "var(--accent, #E8833A)",
                    border: "none",
                    color: "#FFFFFF",
                    cursor: isLoading ? "wait" : "pointer",
                  }}
                >
                  Create
                </button>
              </div>
            </div>
          )}

          {/* Recent Projects */}
          <div className="flex flex-col gap-[8px]">
            <div className="flex items-center gap-[8px] px-[4px]">
              <Clock size={14} style={{ color: "var(--fg-tertiary, #6E6963)" }} />
              <span
                className="text-[12px] font-medium uppercase tracking-[0.05em]"
                style={{ color: "var(--fg-secondary, #A8A29A)" }}
              >
                Recent Projects
              </span>
            </div>
            <RecentsList
              recents={recents}
              onOpen={(path) => void openProject(path)}
              onPin={(path) => void pinRecent(path)}
              onUnpin={(path) => void unpinRecent(path)}
              onRemove={(path) => void removeRecent(path)}
            />
          </div>
        </div>

        {/* Footer — Scratch button */}
        <div
          style={{
            padding: "12px 24px 16px",
            borderTop: "1px solid var(--border-subtle, #2A2724)",
            display: "flex",
            justifyContent: "center",
          }}
        >
          <button
            type="button"
            aria-label="Scratch workspace"
            disabled={isLoading}
            onClick={() => void handleScratch()}
            className="flex items-center gap-[8px] px-[16px] py-[8px] rounded-[8px] text-[13px]"
            style={{
              backgroundColor: "transparent",
              border: "1px solid var(--border-subtle, #2A2724)",
              color: "var(--fg-secondary, #A8A29A)",
              cursor: isLoading ? "wait" : "pointer",
              transition: "border-color 150ms ease, color 150ms ease",
              fontFamily: "var(--font-sans)",
            }}
            onMouseEnter={(e) => {
              (e.currentTarget as HTMLButtonElement).style.borderColor =
                "var(--border-strong, #3A3633)";
              (e.currentTarget as HTMLButtonElement).style.color =
                "var(--fg-primary, #F5F1EB)";
            }}
            onMouseLeave={(e) => {
              (e.currentTarget as HTMLButtonElement).style.borderColor =
                "var(--border-subtle, #2A2724)";
              (e.currentTarget as HTMLButtonElement).style.color =
                "var(--fg-secondary, #A8A29A)";
            }}
          >
            <Sparkles size={14} style={{ color: "var(--accent, #E8833A)" }} />
            Quick Scratch
          </button>
        </div>
      </div>
    </div>
  );
}

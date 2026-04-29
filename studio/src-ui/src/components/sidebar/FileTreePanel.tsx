/**
 * FileTreePanel — placeholder file explorer panel for the sidebar.
 *
 * Phase 14a Task 7 (alpha placeholder):
 * - Shows current project path and name
 * - "File tree coming in beta" message
 * - "Edit HELIOS.md" button — opens a simple textarea editor
 *
 * Phase 14b Task 6 (Repo Intel):
 * - "Repo" section showing branch badge, HEAD sha, dirty dot, recent commits
 * - Calls repo_intel_get on mount when a project is open
 * - has_project_repo=false → shows "No git repo" message
 *
 * The HELIOS.md editor reads via projectReadHeliosMd and saves via
 * projectWriteHeliosMd. Handles missing file gracefully (empty textarea).
 */

import { useState, useCallback, useEffect } from "react";
import { FileText, FolderOpen, GitBranch, Save, X } from "lucide-react";
import { useWorkspaceStore } from "../../stores/workspace-store";
import { commands, type ProjectRepoIntelResponse } from "../../ipc/bindings";

export function FileTreePanel() {
  const currentProject = useWorkspaceStore((s) => s.currentProject);
  const [editing, setEditing] = useState(false);
  const [content, setContent] = useState("");
  const [saving, setSaving] = useState(false);
  const [repoIntel, setRepoIntel] = useState<ProjectRepoIntelResponse | null>(
    null
  );
  const [repoLoading, setRepoLoading] = useState(false);

  // Load HELIOS.md content when editor opens
  useEffect(() => {
    if (!editing || !currentProject) return;
    void (async () => {
      try {
        const result = await commands.projectReadHeliosMd(currentProject.path);
        if (result.status === "ok") {
          setContent(result.data);
        } else {
          // File doesn't exist yet — start with empty content
          setContent("");
        }
      } catch {
        setContent("");
      }
    })();
  }, [editing, currentProject]);

  // Fetch repo intel on mount / when project changes
  useEffect(() => {
    if (!currentProject) {
      setRepoIntel(null);
      return;
    }
    setRepoLoading(true);
    void (async () => {
      try {
        const result = await commands.repoIntelGet(currentProject.path);
        if (result.status === "ok") {
          setRepoIntel(result.data);
        } else {
          setRepoIntel(null);
        }
      } catch {
        setRepoIntel(null);
      } finally {
        setRepoLoading(false);
      }
    })();
  }, [currentProject]);

  const handleSave = useCallback(async () => {
    if (!currentProject) return;
    setSaving(true);
    try {
      await commands.projectWriteHeliosMd(currentProject.path, content);
    } catch {
      // Silent — save failure is shown via disabled state clearing
    } finally {
      setSaving(false);
      setEditing(false);
    }
  }, [currentProject, content]);

  if (!currentProject) {
    return (
      <div
        data-testid="file-tree-panel"
        className="flex flex-col items-center justify-center flex-1 px-4 text-center"
        style={{ color: "var(--color-fg-tertiary)", fontSize: "13px" }}
      >
        <FolderOpen
          size={24}
          strokeWidth={1.5}
          style={{ marginBottom: "8px", opacity: 0.5 }}
        />
        <p>No project open</p>
      </div>
    );
  }

  // ---------------------------------------------------------------------------
  // HELIOS.md editor view
  // ---------------------------------------------------------------------------
  if (editing) {
    return (
      <div data-testid="file-tree-panel" className="flex flex-col flex-1 min-h-0">
        {/* Editor header */}
        <div
          className="flex items-center justify-between shrink-0 px-3 border-b border-[var(--color-border-subtle)]"
          style={{ height: "32px" }}
        >
          <span
            className="text-[var(--color-fg-secondary)] truncate"
            style={{ fontSize: "12px", fontWeight: 500 }}
          >
            HELIOS.md
          </span>
          <div className="flex items-center gap-1">
            <button
              type="button"
              aria-label="Save HELIOS.md"
              data-testid="helios-md-save"
              disabled={saving}
              onClick={() => void handleSave()}
              className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-accent)] hover:bg-[var(--color-bg-raised)] rounded-[var(--radius-sm)] disabled:opacity-50"
              style={{ width: "24px", height: "24px" }}
            >
              <Save size={14} strokeWidth={1.5} />
            </button>
            <button
              type="button"
              aria-label="Close editor"
              data-testid="helios-md-close"
              onClick={() => setEditing(false)}
              className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] rounded-[var(--radius-sm)]"
              style={{ width: "24px", height: "24px" }}
            >
              <X size={14} strokeWidth={1.5} />
            </button>
          </div>
        </div>

        {/* Textarea editor */}
        <textarea
          data-testid="helios-md-editor"
          value={content}
          onChange={(e) => setContent(e.target.value)}
          placeholder="# Project Instructions&#10;&#10;Write instructions for the agent here..."
          className="flex-1 min-h-0 resize-none bg-transparent text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)] focus:outline-none"
          style={{
            padding: "8px 12px",
            fontSize: "12px",
            lineHeight: "1.6",
            fontFamily: "var(--font-mono)",
          }}
        />
      </div>
    );
  }

  // ---------------------------------------------------------------------------
  // Default file tree placeholder view
  // ---------------------------------------------------------------------------
  return (
    <div
      data-testid="file-tree-panel"
      className="flex flex-col flex-1 min-h-0"
    >
      {/* Project info header */}
      <div
        className="flex items-center gap-2 shrink-0 px-3 border-b border-[var(--color-border-subtle)]"
        style={{ height: "32px" }}
      >
        <FolderOpen
          size={14}
          strokeWidth={1.5}
          style={{ color: "var(--color-fg-tertiary)", flexShrink: 0 }}
        />
        <span
          className="text-[var(--color-fg-secondary)] truncate"
          style={{ fontSize: "12px", fontWeight: 500 }}
          title={currentProject.path}
        >
          {currentProject.name}
        </span>
      </div>

      {/* ── Repo Intel section ───────────────────────────────────────────── */}
      <div
        className="shrink-0 border-b border-[var(--color-border-subtle)]"
        style={{ padding: "8px 12px" }}
      >
        {/* Section header */}
        <div
          className="flex items-center gap-1.5"
          style={{ marginBottom: "6px" }}
        >
          <GitBranch
            size={12}
            strokeWidth={1.5}
            style={{ color: "var(--color-fg-tertiary)" }}
          />
          <span
            style={{
              fontSize: "11px",
              fontWeight: 500,
              color: "var(--color-fg-tertiary)",
              textTransform: "uppercase",
              letterSpacing: "0.05em",
            }}
          >
            Repo
          </span>
        </div>

        {/* Loading skeleton */}
        {repoLoading && (
          <div
            data-testid="repo-intel-loading"
            className="flex flex-col gap-1.5"
          >
            <div
              className="rounded animate-pulse"
              style={{
                height: "16px",
                width: "60%",
                background: "var(--color-bg-raised)",
              }}
            />
            <div
              className="rounded animate-pulse"
              style={{
                height: "16px",
                width: "40%",
                background: "var(--color-bg-raised)",
              }}
            />
          </div>
        )}

        {/* No git repo */}
        {!repoLoading && repoIntel !== null && !repoIntel.has_project_repo && (
          <p
            data-testid="repo-intel-no-repo"
            style={{ fontSize: "12px", color: "var(--color-fg-tertiary)" }}
          >
            No git repo
          </p>
        )}

        {/* Repo intel data */}
        {!repoLoading && repoIntel !== null && repoIntel.has_project_repo && (
          <div className="flex flex-col gap-1">
            {/* Branch badge + dirty dot */}
            <div className="flex items-center gap-1.5">
              {repoIntel.dirty && (
                <span
                  data-testid="repo-intel-dirty-dot"
                  title="Uncommitted changes"
                  style={{
                    display: "inline-block",
                    width: "6px",
                    height: "6px",
                    borderRadius: "50%",
                    background: "var(--color-warning, #f59e0b)",
                    flexShrink: 0,
                  }}
                />
              )}
              <span
                data-testid="repo-intel-branch"
                className="truncate"
                style={{
                  fontSize: "12px",
                  fontWeight: 500,
                  color: "var(--color-fg-primary)",
                  fontFamily: "var(--font-mono)",
                }}
              >
                {repoIntel.branch}
              </span>
            </div>

            {/* HEAD sha + commit count */}
            <div
              className="flex items-center gap-2"
              style={{ fontSize: "11px", color: "var(--color-fg-tertiary)" }}
            >
              <span data-testid="repo-intel-head-sha" style={{ fontFamily: "var(--font-mono)" }}>
                {repoIntel.head_sha}
              </span>
              {repoIntel.recent_commits > 0 && (
                <span data-testid="repo-intel-commit-count">
                  {repoIntel.recent_commits.toLocaleString()} commits
                </span>
              )}
            </div>
          </div>
        )}
      </div>

      {/* Placeholder content */}
      <div
        className="flex flex-col items-center justify-center flex-1 px-4 text-center gap-3"
        style={{ color: "var(--color-fg-tertiary)", fontSize: "13px" }}
      >
        <p style={{ lineHeight: "1.5" }}>File tree coming in beta</p>

        {/* Edit HELIOS.md button */}
        <button
          type="button"
          data-testid="edit-helios-md"
          onClick={() => setEditing(true)}
          className="flex items-center gap-1.5 px-3 py-1.5 text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] bg-[var(--color-bg-raised)] hover:bg-[var(--color-bg-hover)] rounded-[var(--radius-md)] transition-colors"
          style={{ fontSize: "12px", fontWeight: 500 }}
        >
          <FileText size={14} strokeWidth={1.5} />
          Edit HELIOS.md
        </button>
      </div>
    </div>
  );
}

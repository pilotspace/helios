/**
 * ProjectsSection -- full project management UI for Settings panel.
 *
 * SET-06 frontend. Plan 12-07 Task 2.
 *
 * Features:
 * - Project list with folder icon, name, and last-used time
 * - Inline "New Project" creation form
 * - Inline rename (click pencil icon, Enter saves, Escape cancels)
 * - Inline archive confirmation
 * - Blocking delete dialog requiring exact name match (T-12-17)
 *
 * Design tokens from tokens.css warm-dark theme.
 */
import { useState, useEffect, useCallback, useRef } from "react";
import { Folder, Plus, Pencil, Archive, Trash2 } from "lucide-react";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { useProjectStore } from "@/stores/project-store";
import type { Project } from "@/ipc/bindings";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Format a timestamp as relative time (e.g., "2 hours ago", "3 days ago"). */
function formatRelativeTime(timestamp: number | null): string {
  if (timestamp === null) return "Never used";
  const diff = Date.now() - timestamp;
  const seconds = Math.floor(diff / 1000);
  if (seconds < 60) return "Just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${String(minutes)}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${String(hours)}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 30) return `${String(days)}d ago`;
  const months = Math.floor(days / 30);
  return `${String(months)}mo ago`;
}

// ---------------------------------------------------------------------------
// ProjectRow
// ---------------------------------------------------------------------------

interface ProjectRowProps {
  project: Project;
  onRename: (id: string, newName: string) => void;
  onArchive: (id: string) => void;
  onDeleteClick: (project: Project) => void;
}

function ProjectRow({ project, onRename, onArchive, onDeleteClick }: ProjectRowProps) {
  const [isEditing, setIsEditing] = useState(false);
  const [editName, setEditName] = useState(project.name);
  const [isArchiving, setIsArchiving] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (isEditing && inputRef.current) {
      inputRef.current.focus();
      inputRef.current.select();
    }
  }, [isEditing]);

  const confirmRename = useCallback(() => {
    const trimmed = editName.trim();
    if (trimmed && trimmed !== project.name) {
      onRename(project.id, trimmed);
    }
    setIsEditing(false);
  }, [editName, project.id, project.name, onRename]);

  const cancelRename = useCallback(() => {
    setEditName(project.name);
    setIsEditing(false);
  }, [project.name]);

  const isArchived = project.status === "Archived";

  return (
    <div
      className="group flex flex-col"
      style={{
        borderBottom: "1px solid var(--border-subtle, #2A2724)",
        opacity: isArchived ? 0.6 : 1,
      }}
    >
      <div className="flex items-center gap-[12px] py-[12px] px-[8px]">
        {/* Folder icon */}
        <Folder
          size={16}
          strokeWidth={1.5}
          style={{ color: "var(--fg-secondary, #A8A29A)", flexShrink: 0 }}
        />

        {/* Name / inline rename */}
        <div className="flex-1 min-w-0">
          {isEditing ? (
            <input
              ref={inputRef}
              type="text"
              value={editName}
              onChange={(e) => setEditName(e.target.value)}
              onBlur={confirmRename}
              onKeyDown={(e) => {
                if (e.key === "Enter") confirmRename();
                if (e.key === "Escape") cancelRename();
              }}
              className="w-full rounded-[4px] px-[6px] py-[2px] text-[14px] outline-none"
              style={{
                backgroundColor: "var(--bg-raised, #24211E)",
                border: "1px solid var(--border-strong, #3A3633)",
                color: "var(--fg-primary, #F5F1EB)",
              }}
              aria-label={`Rename project ${project.name}`}
            />
          ) : (
            <span
              className="text-[14px] truncate block"
              style={{ color: "var(--fg-primary, #F5F1EB)" }}
            >
              {project.name}
            </span>
          )}
        </div>

        {/* Last used time */}
        <span
          className="text-[12px] whitespace-nowrap"
          style={{ color: "var(--fg-secondary, #A8A29A)" }}
        >
          {formatRelativeTime(project.last_used_at)}
        </span>

        {/* Hover action icons */}
        <div className="flex items-center gap-[4px] opacity-0 group-hover:opacity-100 transition-opacity">
          {!isArchived && (
            <>
              <button
                type="button"
                onClick={() => {
                  setEditName(project.name);
                  setIsEditing(true);
                }}
                className="p-[4px] rounded-[4px] hover:bg-[var(--bg-raised,#24211E)]"
                style={{ color: "var(--fg-secondary, #A8A29A)" }}
                aria-label={`Rename project ${project.name}`}
              >
                <Pencil size={14} strokeWidth={1.5} />
              </button>
              <button
                type="button"
                onClick={() => setIsArchiving(true)}
                className="p-[4px] rounded-[4px] hover:bg-[var(--bg-raised,#24211E)]"
                style={{ color: "var(--warning, #E0B050)" }}
                aria-label={`Archive project ${project.name}`}
              >
                <Archive size={14} strokeWidth={1.5} />
              </button>
            </>
          )}
          <button
            type="button"
            onClick={() => onDeleteClick(project)}
            className="p-[4px] rounded-[4px] hover:bg-[var(--bg-raised,#24211E)]"
            style={{ color: "var(--error, #D96565)" }}
            aria-label={`Delete project ${project.name}`}
          >
            <Trash2 size={14} strokeWidth={1.5} />
          </button>
        </div>
      </div>

      {/* Inline archive confirmation */}
      {isArchiving && (
        <div
          className="flex items-center justify-between px-[8px] py-[8px] mb-[4px] rounded-[6px]"
          style={{
            backgroundColor: "color-mix(in srgb, var(--warning, #E0B050) 8%, transparent)",
          }}
        >
          <span
            className="text-[13px]"
            style={{ color: "var(--fg-primary, #F5F1EB)" }}
          >
            Archive &ldquo;{project.name}&rdquo;? Archived projects are hidden but recoverable.
          </span>
          <div className="flex items-center gap-[8px]">
            <button
              type="button"
              onClick={() => {
                onArchive(project.id);
                setIsArchiving(false);
              }}
              className="rounded-[6px] px-[10px] py-[4px] text-[13px] font-medium"
              style={{
                border: "1px solid var(--warning, #E0B050)",
                color: "var(--warning, #E0B050)",
                background: "transparent",
              }}
            >
              Archive Project
            </button>
            <button
              type="button"
              onClick={() => setIsArchiving(false)}
              className="text-[13px]"
              style={{
                color: "var(--fg-secondary, #A8A29A)",
                background: "none",
                border: "none",
                cursor: "pointer",
              }}
            >
              Cancel
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// ProjectsSection
// ---------------------------------------------------------------------------

export function ProjectsSection() {
  const projects = useProjectStore((s) => s.projects);
  const isLoading = useProjectStore((s) => s.isLoading);
  const error = useProjectStore((s) => s.error);
  const loadProjects = useProjectStore((s) => s.loadProjects);
  const createProject = useProjectStore((s) => s.createProject);
  const renameProject = useProjectStore((s) => s.renameProject);
  const archiveProject = useProjectStore((s) => s.archiveProject);
  const deleteProject = useProjectStore((s) => s.deleteProject);

  // Load on mount
  useEffect(() => {
    void loadProjects();
  }, [loadProjects]);

  // Create form state
  const [showCreateForm, setShowCreateForm] = useState(false);
  const [newName, setNewName] = useState("");
  const [newDescription, setNewDescription] = useState("");

  // Delete dialog state
  const [deletingProject, setDeletingProject] = useState<Project | null>(null);
  const [deleteConfirmName, setDeleteConfirmName] = useState("");

  const handleCreate = useCallback(async () => {
    const trimmed = newName.trim();
    if (!trimmed) return;
    await createProject(trimmed, newDescription.trim() || undefined);
    setNewName("");
    setNewDescription("");
    setShowCreateForm(false);
  }, [newName, newDescription, createProject]);

  const handleDelete = useCallback(async () => {
    if (!deletingProject) return;
    await deleteProject(deletingProject.id, deletingProject.name);
    setDeletingProject(null);
    setDeleteConfirmName("");
  }, [deletingProject, deleteProject]);

  // Split projects: active first, archived at bottom
  const activeProjects = projects.filter((p) => p.status === "Active");
  const archivedProjects = projects.filter((p) => p.status === "Archived");

  return (
    <div className="flex flex-col gap-[24px]">
      {/* Header */}
      <div className="flex items-center justify-between">
        <h2
          className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
          style={{ color: "var(--fg-primary, #F5F1EB)" }}
        >
          Manage Projects
        </h2>
        <button
          type="button"
          onClick={() => setShowCreateForm(true)}
          className="flex items-center gap-[6px] rounded-[8px] px-[12px] py-[6px] text-[13px] font-medium"
          style={{
            border: "1px solid var(--accent, #E8833A)",
            color: "var(--accent, #E8833A)",
            background: "transparent",
          }}
        >
          <Plus size={14} strokeWidth={2} />
          New Project
        </button>
      </div>

      {/* Error banner */}
      {error && (
        <div
          className="rounded-[8px] px-[12px] py-[8px] text-[13px]"
          style={{
            backgroundColor: "color-mix(in srgb, var(--error, #D96565) 10%, transparent)",
            color: "var(--error, #D96565)",
          }}
        >
          {error}
        </div>
      )}

      {/* Create form */}
      {showCreateForm && (
        <div
          className="flex flex-col gap-[8px] rounded-[8px] p-[12px]"
          style={{
            backgroundColor: "var(--bg-raised, #24211E)",
            border: "1px solid var(--border-subtle, #2A2724)",
          }}
        >
          <Input
            type="text"
            placeholder="Project name"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleCreate();
              if (e.key === "Escape") setShowCreateForm(false);
            }}
            className="text-[13px]"
            style={{
              backgroundColor: "var(--bg-deep, #0F0E0D)",
              border: "1px solid var(--border-subtle, #2A2724)",
              color: "var(--fg-primary, #F5F1EB)",
            }}
            aria-label="New project name"
            autoFocus
          />
          <textarea
            placeholder="Description (optional)"
            value={newDescription}
            onChange={(e) => setNewDescription(e.target.value)}
            rows={2}
            className="w-full rounded-[6px] px-[10px] py-[6px] text-[13px] resize-none outline-none"
            style={{
              backgroundColor: "var(--bg-deep, #0F0E0D)",
              border: "1px solid var(--border-subtle, #2A2724)",
              color: "var(--fg-primary, #F5F1EB)",
            }}
            aria-label="New project description"
          />
          <div className="flex items-center gap-[8px]">
            <Button
              size="sm"
              onClick={() => void handleCreate()}
              disabled={!newName.trim()}
              className="text-[13px]"
              style={{
                backgroundColor: "var(--accent, #E8833A)",
                color: "#fff",
              }}
            >
              Create Project
            </Button>
            <button
              type="button"
              onClick={() => {
                setShowCreateForm(false);
                setNewName("");
                setNewDescription("");
              }}
              className="text-[13px]"
              style={{
                color: "var(--fg-secondary, #A8A29A)",
                background: "none",
                border: "none",
                cursor: "pointer",
              }}
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {/* Loading state */}
      {isLoading && (
        <div
          className="flex items-center justify-center py-[24px] text-[13px]"
          style={{ color: "var(--fg-tertiary, #6E6963)" }}
        >
          Loading projects...
        </div>
      )}

      {/* Empty state */}
      {!isLoading && projects.length === 0 && (
        <div
          className="flex flex-col items-center justify-center text-center py-[48px]"
          style={{ gap: "12px" }}
        >
          <h3
            className="text-[28px] font-semibold leading-[1.2] tracking-[-0.02em]"
            style={{ color: "var(--fg-primary, #F5F1EB)", margin: 0 }}
          >
            No projects yet
          </h3>
          <p
            className="text-[15px] leading-[1.55]"
            style={{
              color: "var(--fg-secondary, #A8A29A)",
              margin: 0,
              maxWidth: "400px",
            }}
          >
            Create a project to scope sessions, memory, and artifacts together.
          </p>
        </div>
      )}

      {/* Active projects list */}
      {activeProjects.length > 0 && (
        <div className="flex flex-col">
          {activeProjects.map((project) => (
            <ProjectRow
              key={project.id}
              project={project}
              onRename={(id, name) => void renameProject(id, name)}
              onArchive={(id) => void archiveProject(id)}
              onDeleteClick={setDeletingProject}
            />
          ))}
        </div>
      )}

      {/* Archived projects section */}
      {archivedProjects.length > 0 && (
        <div className="flex flex-col gap-[8px]">
          <span
            className="text-[12px] font-[450] uppercase tracking-[0.05em]"
            style={{ color: "var(--fg-secondary, #A8A29A)" }}
          >
            Archived
          </span>
          <div className="flex flex-col">
            {archivedProjects.map((project) => (
              <ProjectRow
                key={project.id}
                project={project}
                onRename={(id, name) => void renameProject(id, name)}
                onArchive={(id) => void archiveProject(id)}
                onDeleteClick={setDeletingProject}
              />
            ))}
          </div>
        </div>
      )}

      {/* Delete confirmation dialog */}
      <Dialog
        open={deletingProject !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDeletingProject(null);
            setDeleteConfirmName("");
          }
        }}
      >
        <DialogContent
          style={{
            backgroundColor: "var(--bg-panel, #1A1816)",
            border: "1px solid var(--border-subtle, #2A2724)",
          }}
        >
          <DialogHeader>
            <DialogTitle
              style={{ color: "var(--fg-primary, #F5F1EB)" }}
            >
              Delete &ldquo;{deletingProject?.name}&rdquo;?
            </DialogTitle>
            <DialogDescription
              className="text-[13px] leading-[1.5]"
              style={{ color: "var(--fg-secondary, #A8A29A)" }}
            >
              This action is permanent and cannot be undone. All sessions,
              memory entries, and artifacts scoped to this project will be
              permanently deleted.
            </DialogDescription>
          </DialogHeader>

          <div className="flex flex-col gap-[8px]">
            <label
              className="text-[12px]"
              style={{ color: "var(--fg-tertiary, #6E6963)" }}
              htmlFor="delete-confirm-input"
            >
              Type &ldquo;{deletingProject?.name}&rdquo; to confirm
            </label>
            <Input
              id="delete-confirm-input"
              type="text"
              value={deleteConfirmName}
              onChange={(e) => setDeleteConfirmName(e.target.value)}
              placeholder={`Type "${deletingProject?.name ?? ""}" to confirm`}
              className="text-[13px]"
              style={{
                backgroundColor: "var(--bg-raised, #24211E)",
                border: "1px solid var(--border-subtle, #2A2724)",
                color: "var(--fg-primary, #F5F1EB)",
              }}
              autoFocus
            />
          </div>

          <DialogFooter>
            <button
              type="button"
              onClick={() => {
                setDeletingProject(null);
                setDeleteConfirmName("");
              }}
              className="rounded-[6px] px-[12px] py-[6px] text-[13px]"
              style={{
                color: "var(--fg-secondary, #A8A29A)",
                background: "none",
                border: "none",
                cursor: "pointer",
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={() => void handleDelete()}
              disabled={deleteConfirmName !== deletingProject?.name}
              className="rounded-[6px] px-[12px] py-[6px] text-[13px] font-medium disabled:opacity-40 disabled:cursor-not-allowed"
              style={{
                backgroundColor: "var(--error, #D96565)",
                color: "#fff",
                border: "none",
                cursor: deleteConfirmName === deletingProject?.name ? "pointer" : "not-allowed",
              }}
            >
              Delete Project
            </button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

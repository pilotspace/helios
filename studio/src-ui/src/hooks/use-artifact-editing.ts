/**
 * useArtifactEditing -- React hook for inline artifact editing lifecycle.
 *
 * Provides: isEditing, startEditing, cancelEditing, handleContentChange, handleSave.
 *
 * Editing lifecycle:
 * 1. User clicks into editor -> startEditing(artifactId)
 * 2. User types -> handleContentChange(newContent) -> setUnsavedContent + reset 2s autosave timer
 * 3. Autosave fires after 2000ms inactivity -> handleSave
 * 4. Cmd+S triggers immediate handleSave
 * 5. Escape triggers cancelEditing (discards unsaved changes)
 * 6. handleSave: saveEdit -> artifactUpdate IPC -> saveEditComplete on success / saveEditError on failure
 *
 * Threat mitigations:
 * - T-08-08: 2000ms debounce prevents IPC flood; reentry guard prevents save during saving
 * - T-08-09: IPC always passes created_by: "user" for manual edits
 *
 * @module
 */
import { useEffect, useRef, useCallback, useMemo } from "react";
import { useArtifactStore } from "../stores/artifact-store";
import { commands } from "../ipc/bindings";

/** Autosave delay in milliseconds. */
const AUTOSAVE_DELAY_MS = 2000;

// ---------------------------------------------------------------------------
// Testable controller (no React hooks -- pure logic + timers)
// ---------------------------------------------------------------------------

/**
 * EditingController -- encapsulates editing lifecycle logic without React.
 * Extracted for testability: tests call this directly without renderHook.
 */
export interface EditingController {
  /** Handle content change from editor. Sets unsaved content and starts autosave timer. */
  handleContentChange: (content: string) => void;
  /** Save current unsaved content via IPC. No-op if nothing to save or already saving. */
  handleSave: () => Promise<void>;
  /** Cancel editing, discard unsaved changes. */
  handleCancel: () => void;
  /** Cleanup timers. Must be called on unmount. */
  cleanup: () => void;
}

/**
 * Create an editing controller for a given artifact ID.
 * This is the core logic used by both the React hook and direct tests.
 */
export function createEditingController(artifactId: string): EditingController {
  let autosaveTimer: ReturnType<typeof setTimeout> | null = null;

  function clearAutosaveTimer() {
    if (autosaveTimer !== null) {
      clearTimeout(autosaveTimer);
      autosaveTimer = null;
    }
  }

  async function handleSave(): Promise<void> {
    const store = useArtifactStore.getState();
    const unsaved = store.getUnsavedContent(artifactId);

    // No-op if nothing to save
    if (unsaved === null) return;

    // Reentry guard: don't save if already saving (T-08-08)
    const currentState = store.getEditingState(artifactId);
    if (currentState === "saving") return;

    // Clear autosave timer since we're saving now
    clearAutosaveTimer();

    // Transition to saving state
    store.saveEdit(artifactId, unsaved);

    try {
      const result = await commands.artifactUpdate(
        artifactId,
        unsaved,
        "user",
        null,
      );

      if (result.status === "ok") {
        useArtifactStore
          .getState()
          .saveEditComplete(
            artifactId,
            result.data.version_id,
            result.data.version_number,
          );
      } else {
        useArtifactStore
          .getState()
          .saveEditError(artifactId, String(result.error));
      }
    } catch (err: unknown) {
      const message =
        err instanceof Error ? err.message : "Unknown save error";
      useArtifactStore.getState().saveEditError(artifactId, message);
    }
  }

  function handleContentChange(content: string): void {
    useArtifactStore.getState().setUnsavedContent(artifactId, content);

    // Reset autosave timer
    clearAutosaveTimer();

    autosaveTimer = setTimeout(() => {
      autosaveTimer = null;
      // Reentry guard: only autosave if still in editing state
      const state = useArtifactStore.getState().getEditingState(artifactId);
      if (state === "editing") {
        void handleSave();
      }
    }, AUTOSAVE_DELAY_MS);
  }

  function handleCancel(): void {
    clearAutosaveTimer();
    useArtifactStore.getState().cancelEditing(artifactId);
  }

  function cleanup(): void {
    clearAutosaveTimer();
  }

  return { handleContentChange, handleSave, handleCancel, cleanup };
}

// ---------------------------------------------------------------------------
// React hook
// ---------------------------------------------------------------------------

/** Return type of useArtifactEditing. */
export interface UseArtifactEditingResult {
  /** Whether the artifact is currently being edited. */
  isEditing: boolean;
  /** Whether the artifact is currently being saved. */
  isSaving: boolean;
  /** Enter editing mode. */
  startEditing: () => void;
  /** Cancel editing and discard changes. */
  cancelEditing: () => void;
  /** Handle editor content change (triggers autosave timer). */
  handleContentChange: (content: string) => void;
  /** Trigger immediate save. */
  handleSave: () => Promise<void>;
}

/**
 * React hook for artifact inline editing lifecycle.
 *
 * Manages autosave (2s debounce), Cmd+S, Escape, and IPC calls.
 * Must be used within a React component.
 */
export function useArtifactEditing(artifactId: string): UseArtifactEditingResult {
  const editingState = useArtifactStore((s) => s.getEditingState(artifactId));
  const storeStartEditing = useArtifactStore((s) => s.startEditing);

  const isEditing = editingState === "editing" || editingState === "saving";
  const isSaving = editingState === "saving";

  // Create controller ref (stable across renders)
  const controllerRef = useRef<EditingController | null>(null);
  if (controllerRef.current === null) {
    controllerRef.current = createEditingController(artifactId);
  }

  // Recreate controller if artifactId changes
  const prevIdRef = useRef(artifactId);
  if (prevIdRef.current !== artifactId) {
    controllerRef.current.cleanup();
    controllerRef.current = createEditingController(artifactId);
    prevIdRef.current = artifactId;
  }

  // Cleanup on unmount
  useEffect(() => {
    return () => {
      controllerRef.current?.cleanup();
    };
  }, []);

  // Keyboard listeners: Cmd+S and Escape (only when editing)
  useEffect(() => {
    if (!isEditing) return;

    function handleKeyDown(e: KeyboardEvent) {
      // Cmd+S (Mac) / Ctrl+S (Windows/Linux)
      if ((e.metaKey || e.ctrlKey) && e.key === "s") {
        e.preventDefault();
        void controllerRef.current?.handleSave();
      }

      // Escape cancels editing
      if (e.key === "Escape") {
        e.preventDefault();
        controllerRef.current?.handleCancel();
      }
    }

    document.addEventListener("keydown", handleKeyDown);
    return () => document.removeEventListener("keydown", handleKeyDown);
  }, [isEditing]);

  const startEditing = useCallback(() => {
    storeStartEditing(artifactId);
  }, [storeStartEditing, artifactId]);

  const cancelEditing = useCallback(() => {
    controllerRef.current?.handleCancel();
  }, []);

  const handleContentChange = useCallback((content: string) => {
    controllerRef.current?.handleContentChange(content);
  }, []);

  const handleSave = useCallback(async () => {
    await controllerRef.current?.handleSave();
  }, []);

  return useMemo(
    () => ({
      isEditing,
      isSaving,
      startEditing,
      cancelEditing,
      handleContentChange,
      handleSave,
    }),
    [isEditing, isSaving, startEditing, cancelEditing, handleContentChange, handleSave],
  );
}

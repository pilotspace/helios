/**
 * useSurgicalRegen — hook for Monaco selection-based surgical regeneration.
 *
 * Reads Monaco editor selection range and prefills the composer with
 * targeted rewrite or explanation prompts. Only the selected lines are
 * referenced in the prompt, enabling focused AI interaction.
 *
 * @module
 */
import { useCallback, useState, useEffect } from "react";
import { useComposerStore } from "../stores/composer-store";
import { useArtifactStore } from "../stores/artifact-store";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/** Minimal Monaco editor interface needed by surgical regen. */
export interface MonacoEditorLike {
  getSelection(): { startLineNumber: number; endLineNumber: number; isEmpty(): boolean } | null;
  getModel(): { getValueInRange(range: unknown): string } | null;
  onDidChangeCursorSelection?(listener: () => void): { dispose(): void };
}

/** Options for the surgical regen controller factory. */
export interface SurgicalRegenControllerOptions {
  artifactId: string;
  getEditor: () => MonacoEditorLike | null;
}

/** Selection data extracted from Monaco. */
export interface SelectionData {
  startLine: number;
  endLine: number;
  text: string;
}

// ---------------------------------------------------------------------------
// Core logic (testable without React)
// ---------------------------------------------------------------------------

/**
 * Get the artifact title from the store for the given artifact ID.
 */
function getArtifactTitle(artifactId: string): string {
  const state = useArtifactStore.getState();
  const tab = state.tabs.find((t) => t.artifactId === artifactId);
  return tab?.title ?? "artifact";
}

/**
 * Extract the current selection from a Monaco editor instance.
 */
function extractSelection(editor: MonacoEditorLike): SelectionData | null {
  const sel = editor.getSelection();
  if (!sel || sel.isEmpty()) return null;

  const model = editor.getModel();
  if (!model) return null;

  const text = model.getValueInRange(sel);
  if (!text) return null;

  return {
    startLine: sel.startLineNumber,
    endLine: sel.endLineNumber,
    text,
  };
}

/**
 * Creates a surgical regen controller with the core logic.
 *
 * Extracted from the React hook for testability without renderHook.
 */
export function createSurgicalRegenController(options: SurgicalRegenControllerOptions) {
  const { artifactId, getEditor } = options;

  function hasSelection(): boolean {
    const editor = getEditor();
    if (!editor) return false;
    const sel = editor.getSelection();
    return sel != null && !sel.isEmpty();
  }

  function getSelection(): SelectionData | null {
    const editor = getEditor();
    if (!editor) return null;
    return extractSelection(editor);
  }

  function handleRewrite(): void {
    const sel = getSelection();
    if (!sel) return;

    const title = getArtifactTitle(artifactId);
    const prompt = `Rewrite lines ${sel.startLine}-${sel.endLine} of ${title}: \n\n\`\`\`\n${sel.text}\n\`\`\``;

    useComposerStore.getState().setText(prompt);
  }

  function handleExplain(): void {
    const sel = getSelection();
    if (!sel) return;

    const title = getArtifactTitle(artifactId);
    const prompt = `Explain this code from ${title}, lines ${sel.startLine}-${sel.endLine}: \n\n\`\`\`\n${sel.text}\n\`\`\``;

    useComposerStore.getState().setText(prompt);
  }

  return { hasSelection, getSelection, handleRewrite, handleExplain };
}

// ---------------------------------------------------------------------------
// React hook
// ---------------------------------------------------------------------------

/**
 * React hook wrapping the surgical regeneration logic.
 *
 * @param artifactId - The artifact being edited
 * @param editorRef - Ref to the Monaco editor instance
 */
export function useSurgicalRegen(
  artifactId: string,
  editorRef: React.RefObject<MonacoEditorLike | null>,
) {
  const [hasSelection, setHasSelection] = useState(false);

  const controller = createSurgicalRegenController({
    artifactId,
    getEditor: () => editorRef.current,
  });

  // Track selection changes in the Monaco editor
  useEffect(() => {
    const editor = editorRef.current;
    if (!editor?.onDidChangeCursorSelection) return;

    const disposable = editor.onDidChangeCursorSelection(() => {
      setHasSelection(controller.hasSelection());
    });

    return () => disposable.dispose();
  }, [editorRef, controller]);

  const handleRewrite = useCallback(() => {
    controller.handleRewrite();
  }, [controller]);

  const handleExplain = useCallback(() => {
    controller.handleExplain();
  }, [controller]);

  const selection = controller.getSelection();

  return {
    hasSelection,
    selection,
    handleRewrite,
    handleExplain,
  };
}

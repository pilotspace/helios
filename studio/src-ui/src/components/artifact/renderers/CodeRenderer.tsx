/**
 * CodeRenderer -- Monaco-based code display for code, json, yaml, toml artifacts.
 *
 * Configuration per 07-UI-SPEC:
 * - Custom "helios-dark" theme extending VS Code Dark+ mapped to Helios tokens
 * - Geist Mono 13px, lineHeight 1.6
 * - readOnly: controlled by `onEdit` prop (default false = readOnly)
 * - minimap disabled (too noisy at 40% pane width)
 * - scrollBeyondLastLine: false
 * - wordWrap: "off" (horizontal scroll)
 * - automaticLayout: true (responds to pane resize)
 * - folding: true (for JSON/YAML/TOML regions)
 *
 * Phase 8 (ART-06):
 * - onEdit=true: Monaco writable mode, context menu enabled, cursor line highlight
 * - Click in readOnly mode calls onStartEditing to enter edit mode
 * - Cmd+Z/Y: Monaco native undo/redo (default behavior when editing)
 *
 * Phase 8 (ART-08):
 * - Right-click on selected text shows "Ask Helios to rewrite this selection"
 * - CodeSelectionContextMenu wraps editor; Monaco's own contextmenu disabled when editing
 * - useSurgicalRegen hook provides rewrite/explain prefill logic
 *
 * Default export for React.lazy compatibility.
 */
import { useCallback, useRef, useState } from "react";
import Editor, { type BeforeMount, type OnMount } from "@monaco-editor/react";
import { LoadingFallback } from "./LoadingFallback";
import { CodeSelectionContextMenu } from "../CodeSelectionContextMenu";
import { useSurgicalRegen, type MonacoEditorLike } from "../../../hooks/use-surgical-regen";

/** Props passed from RendererRouter. */
interface CodeRendererProps {
  /** Full artifact content string. */
  content: string;
  /** Monaco language identifier (e.g. "plaintext", "json", "yaml", "toml"). */
  language?: string;
  /** Artifact ID for keying. */
  artifactId: string;
  /** Whether editing mode is active. Default false (readOnly). */
  onEdit?: boolean;
  /** Callback when editor content changes (editing mode only). */
  onContentChange?: (content: string) => void;
  /** Callback to enter editing mode (click in readOnly mode). */
  onStartEditing?: () => void;
}

/**
 * Define the Helios dark theme before Monaco mounts.
 *
 * Maps Helios design tokens to Monaco editor theme rules:
 * - editor.background: --bg-deep (#0F0E0D)
 * - editor.foreground: --fg-primary (#F5F1EB)
 * - editorLineNumber.foreground: --fg-tertiary (#6E6963)
 * - editor.selectionBackground: --accent-weak (#E8833A33)
 */
const handleBeforeMount: BeforeMount = (monaco) => {
  monaco.editor.defineTheme("helios-dark", {
    base: "vs-dark",
    inherit: true,
    rules: [],
    colors: {
      "editor.background": "#0F0E0D",
      "editor.foreground": "#F5F1EB",
      "editorLineNumber.foreground": "#6E6963",
      "editorLineNumber.activeForeground": "#A8A29A",
      "editor.selectionBackground": "#E8833A33",
      "editor.lineHighlightBackground": "#1A181600",
      "editorCursor.foreground": "#F5F1EB",
      "editorWidget.background": "#1A1816",
      "editorWidget.border": "#2A2724",
      "editorSuggestWidget.background": "#1A1816",
      "editorSuggestWidget.border": "#2A2724",
      "editorSuggestWidget.selectedBackground": "#24211E",
      "editorGutter.background": "#0F0E0D",
      "scrollbar.shadow": "#00000000",
      "scrollbarSlider.background": "#6E696333",
      "scrollbarSlider.hoverBackground": "#6E696366",
      "scrollbarSlider.activeBackground": "#6E696399",
    },
  });
};

export default function CodeRenderer({
  content,
  language = "plaintext",
  artifactId,
  onEdit = false,
  onContentChange,
  onStartEditing,
}: CodeRendererProps) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any -- Monaco editor instance type from onMount
  const editorRef = useRef<any>(null);
  const surgicalEditorRef = useRef<MonacoEditorLike | null>(null);
  const [selectionActive, setSelectionActive] = useState(false);

  // Surgical regen hook — provides rewrite/explain prefill for selected code
  const { handleRewrite, handleExplain } = useSurgicalRegen(
    artifactId,
    surgicalEditorRef,
  );

  /**
   * On mount, wire up click-to-edit behavior.
   * When readOnly, clicking in the editor triggers onStartEditing.
   */
  const handleMount: OnMount = useCallback(
    (editor) => {
      editorRef.current = editor;
      surgicalEditorRef.current = editor as unknown as MonacoEditorLike;

      // Track selection changes for context menu visibility
      editor.onDidChangeCursorSelection(() => {
        const sel = editor.getSelection();
        setSelectionActive(sel != null && !sel.isEmpty());
      });

      // Click-to-edit: when readOnly, mouse down starts editing.
      // startEditing is idempotent (re-setting "editing" is harmless),
      // so no guard needed. Once editing starts, onEdit prop flips
      // readOnly off and this handler becomes a no-op on subsequent clicks.
      if (onStartEditing) {
        editor.onMouseDown(() => {
          onStartEditing();
        });
      }
    },
    [onStartEditing],
  );

  /**
   * Handle content changes in editing mode.
   * Called by Monaco's onChange handler.
   */
  const handleChange = useCallback(
    (value: string | undefined) => {
      if (value !== undefined && onContentChange) {
        onContentChange(value);
      }
    },
    [onContentChange],
  );

  const editorElement = (
    <Editor
      height="100%"
      language={language}
      value={content}
      theme="helios-dark"
      beforeMount={handleBeforeMount}
      onMount={handleMount}
      onChange={onEdit ? handleChange : undefined}
      loading={<LoadingFallback />}
      options={{
        readOnly: !onEdit,
        minimap: { enabled: false },
        scrollBeyondLastLine: false,
        wordWrap: "off",
        automaticLayout: true,
        folding: true,
        fontSize: 13,
        fontFamily:
          "'Geist Mono Variable', 'Geist Mono', ui-monospace, SFMono-Regular, 'SF Mono', Consolas, monospace",
        lineHeight: 1.6 * 13, // 1.6 ratio at 13px = ~20.8px
        padding: { top: 16, bottom: 16 },
        // Editing mode: show cursor line highlight; readOnly: none
        renderLineHighlight: onEdit ? "gutter" : "none",
        overviewRulerLanes: 0,
        hideCursorInOverviewRuler: true,
        overviewRulerBorder: false,
        scrollbar: {
          verticalScrollbarSize: 8,
          horizontalScrollbarSize: 8,
          useShadows: false,
        },
        // Disable Monaco's own context menu — Radix CodeSelectionContextMenu handles it
        contextmenu: false,
        quickSuggestions: false,
        suggestOnTriggerCharacters: false,
        parameterHints: { enabled: false },
        tabCompletion: "off",
        wordBasedSuggestions: "off",
        links: true,
        occurrencesHighlight: "off",
        selectionHighlight: false,
        codeLens: false,
        inlayHints: { enabled: "off" },
        // Cursor line background in editing mode: --accent-weak
        ...(onEdit
          ? {
              lineHighlightBackground: "#E8833A33",
            }
          : {}),
      }}
    />
  );

  return (
    <div
      data-testid={`code-renderer-${artifactId}`}
      className="h-full w-full"
    >
      {onEdit ? (
        <CodeSelectionContextMenu
          hasSelection={selectionActive}
          onRewrite={handleRewrite}
          onExplain={handleExplain}
        >
          {editorElement}
        </CodeSelectionContextMenu>
      ) : (
        editorElement
      )}
    </div>
  );
}

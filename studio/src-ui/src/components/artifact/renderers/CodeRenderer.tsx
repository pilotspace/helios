/**
 * CodeRenderer — Monaco-based code display for code, json, yaml, toml artifacts.
 *
 * Configuration per 07-UI-SPEC:
 * - Custom "helios-dark" theme extending VS Code Dark+ mapped to Helios tokens
 * - Geist Mono 13px, lineHeight 1.6
 * - readOnly: true (Phase 7 — Phase 8 enables editing)
 * - minimap disabled (too noisy at 40% pane width)
 * - scrollBeyondLastLine: false
 * - wordWrap: "off" (horizontal scroll)
 * - automaticLayout: true (responds to pane resize)
 * - folding: true (for JSON/YAML/TOML regions)
 *
 * Default export for React.lazy compatibility.
 */
import Editor, { type BeforeMount } from "@monaco-editor/react";
import { LoadingFallback } from "./LoadingFallback";

/** Props passed from RendererRouter. */
interface CodeRendererProps {
  /** Full artifact content string. */
  content: string;
  /** Monaco language identifier (e.g. "plaintext", "json", "yaml", "toml"). */
  language?: string;
  /** Artifact ID for keying. */
  artifactId: string;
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
}: CodeRendererProps) {
  return (
    <div
      data-testid={`code-renderer-${artifactId}`}
      className="h-full w-full"
    >
      <Editor
        height="100%"
        language={language}
        value={content}
        theme="helios-dark"
        beforeMount={handleBeforeMount}
        loading={<LoadingFallback />}
        options={{
          readOnly: true,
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
          renderLineHighlight: "none",
          overviewRulerLanes: 0,
          hideCursorInOverviewRuler: true,
          overviewRulerBorder: false,
          scrollbar: {
            verticalScrollbarSize: 8,
            horizontalScrollbarSize: 8,
            useShadows: false,
          },
          // Disable features not needed in read-only mode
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
        }}
      />
    </div>
  );
}

import { useState } from "react";
import { TitleBar } from "./TitleBar";
import { Sidebar } from "./Sidebar";
import { ChatPane } from "./ChatPane";
import { Gutter } from "./Gutter";
import { ArtifactPane } from "./ArtifactPane";
import { TooltipProvider } from "@/components/ui/tooltip";

/**
 * Three-column shell layout.
 *
 * ```
 * ┌─────────────────────────────────────────────────┐
 * │  Title Bar (40px, data-tauri-drag-region)        │
 * ├──────────┬─────────────────┬──┬─────────────────┤
 * │ Sidebar  │   Chat Pane     │G │ Artifact Pane   │
 * │ 280px    │   flex-1        │u │ 40% (hidden     │
 * │ (56px    │   max 760px     │t │  by default)    │
 * │  rail)   │   centered      │  │                 │
 * └──────────┴─────────────────┴──┴─────────────────┘
 * ```
 */
export function Shell() {
  // Artifact pane starts hidden — will be toggled by agent events in Phase 7
  const [artifactVisible, setArtifactVisible] = useState(false);

  return (
    <TooltipProvider>
      <div className="flex flex-col h-screen overflow-hidden bg-[var(--color-bg-deep)]">
        <TitleBar />

        <div className="flex flex-1 min-h-0">
          <Sidebar />
          <ChatPane />
          {artifactVisible && (
            <>
              <Gutter />
              <ArtifactPane visible={artifactVisible} />
            </>
          )}
        </div>

        {/* Debug toggle for artifact pane visibility (remove in Phase 7) */}
        <button
          onClick={() => setArtifactVisible(!artifactVisible)}
          className="fixed bottom-4 right-4 px-3 py-1 text-ui-micro bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-[var(--radius-md)] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] z-50"
          style={{ transitionDuration: "var(--duration-fast)" }}
        >
          {artifactVisible ? "Hide" : "Show"} Artifact Pane
        </button>
      </div>
    </TooltipProvider>
  );
}

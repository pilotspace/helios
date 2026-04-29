/**
 * ExportSection -- Settings panel wrapper for session export (SET-07).
 *
 * Renders in Settings → Account → Export Data. Opens the shared
 * ExportDialog for the currently active session.
 *
 * When no session is active, the Export button is disabled.
 */

import { useState } from "react";
import { Button } from "@/components/ui/button";
import { ExportDialog } from "@/components/chat/ExportDialog";
import { useSessionStore } from "@/stores/session-store";

export function ExportSection() {
  const [exportOpen, setExportOpen] = useState(false);
  const sessionId = useSessionStore((s) => s.activeSessionId);

  return (
    <div className="flex flex-col gap-[24px]">
      <h2
        className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
        style={{ color: "var(--fg-primary, #F5F1EB)" }}
      >
        Export Data
      </h2>
      <div
        className="rounded-[12px] border border-[var(--border-subtle,#2A2724)] p-[16px]"
        style={{
          backgroundColor: "var(--bg-raised, #24211E)",
        }}
      >
        <div className="flex items-center justify-between">
          <div className="flex flex-col gap-[2px]">
            <p
              className="text-[14px] font-medium"
              style={{ color: "var(--fg-primary, #F5F1EB)" }}
            >
              Export current session
            </p>
            <p
              className="text-[12px]"
              style={{ color: "var(--fg-secondary, #A8A29A)" }}
            >
              Save conversation as Markdown or JSON
            </p>
          </div>
          <Button
            variant="outline"
            size="sm"
            onClick={() => setExportOpen(true)}
            disabled={!sessionId}
            style={{
              fontSize: "13px",
              borderColor: "var(--border-subtle, #2A2724)",
              color: "var(--fg-primary, #F5F1EB)",
            }}
          >
            Export
          </Button>
        </div>
      </div>

      {!sessionId && (
        <p
          className="text-[12px]"
          style={{ color: "var(--fg-tertiary, #6E6963)" }}
        >
          Select a session to enable export.
        </p>
      )}

      {sessionId && (
        <ExportDialog
          open={exportOpen}
          onOpenChange={setExportOpen}
          sessionId={sessionId}
        />
      )}
    </div>
  );
}

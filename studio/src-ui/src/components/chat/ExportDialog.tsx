/**
 * ExportDialog -- modal for exporting a session as Markdown or JSON.
 *
 * Two entry points: sidebar SessionContextMenu "Export" item and
 * Settings → Account → Export Data section. Both share this component.
 *
 * Design spec (12-UI-SPEC.md SET-07):
 * - Dialog: 480px max-width, bg: var(--bg-raised)
 * - Format selector: segmented 2-option (Markdown / JSON)
 * - Actions: [Download (accent)] [Copy to Clipboard (ghost)] [Cancel (ghost)]
 * - Toast: sonner, 2s duration
 *
 * Download flow: session_export IPC → tauri save dialog → writeTextFile → toast
 * Copy flow: session_export IPC → navigator.clipboard.writeText → toast
 *
 * Threat T-12-20: User intentionally exports own data. Accepted.
 * Threat T-12-22: Preview collapsed by default. Accepted.
 */

import { useState, useCallback } from "react";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogFooter,
  DialogTitle,
  DialogDescription,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { commands } from "@/ipc/bindings";
import type { ExportFormat } from "@/ipc/bindings";
import { save } from "@tauri-apps/plugin-dialog";
import { writeTextFile } from "@tauri-apps/plugin-fs";
import { toast } from "sonner";
import { Download, Copy } from "lucide-react";

// ---------------------------------------------------------------------------
// Format options for the segmented control
// ---------------------------------------------------------------------------

const FORMAT_OPTIONS: { value: ExportFormat; label: string }[] = [
  { value: "Markdown", label: "Markdown" },
  { value: "Json", label: "JSON" },
];

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface ExportDialogProps {
  /** Whether the dialog is open. */
  open: boolean;
  /** Callback to open/close the dialog. */
  onOpenChange: (open: boolean) => void;
  /** Session ID to export. */
  sessionId: string;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function ExportDialog({
  open,
  onOpenChange,
  sessionId,
}: ExportDialogProps) {
  const [format, setFormat] = useState<ExportFormat>("Markdown");
  const [isLoading, setIsLoading] = useState(false);

  // -------------------------------------------------------------------------
  // Download flow
  // -------------------------------------------------------------------------

  const handleDownload = useCallback(async () => {
    setIsLoading(true);
    try {
      const result = await commands.sessionExport(sessionId, format);
      if (result.status !== "ok") {
        toast.error("Export failed");
        return;
      }

      const { content, filename_hint } = result.data;
      const filters =
        format === "Markdown"
          ? [{ name: "Markdown", extensions: ["md"] }]
          : [{ name: "JSON", extensions: ["json"] }];

      const path = await save({ defaultPath: filename_hint, filters });
      if (path) {
        await writeTextFile(path, content);
        toast(`Downloading ${filename_hint}...`, { duration: 2000 });
      }
      onOpenChange(false);
    } catch {
      toast.error("Export failed");
    } finally {
      setIsLoading(false);
    }
  }, [sessionId, format, onOpenChange]);

  // -------------------------------------------------------------------------
  // Copy flow
  // -------------------------------------------------------------------------

  const handleCopy = useCallback(async () => {
    setIsLoading(true);
    try {
      const result = await commands.sessionExport(sessionId, format);
      if (result.status !== "ok") {
        toast.error("Export failed");
        return;
      }

      await navigator.clipboard.writeText(result.data.content);
      toast("Copied to clipboard", { duration: 2000 });
      onOpenChange(false);
    } catch {
      toast.error("Copy failed");
    } finally {
      setIsLoading(false);
    }
  }, [sessionId, format, onOpenChange]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        aria-label="Export session"
        className="flex flex-col gap-[16px] p-[24px]"
        showCloseButton={false}
        style={{
          maxWidth: "480px",
          width: "480px",
          backgroundColor: "var(--bg-raised, #24211E)",
          border: "1px solid var(--border-subtle, #2A2724)",
          borderRadius: "12px",
        }}
      >
        <DialogHeader className="gap-[4px]">
          <DialogTitle
            className="text-[18px] font-semibold"
            style={{ color: "var(--fg-primary, #F5F1EB)" }}
          >
            Export Session
          </DialogTitle>
          <DialogDescription
            className="text-[13px]"
            style={{ color: "var(--fg-secondary, #A8A29A)" }}
          >
            Save this conversation as a file or copy to clipboard.
          </DialogDescription>
        </DialogHeader>

        {/* Format selector -- segmented control */}
        <div className="flex flex-col gap-[8px]">
          <span
            className="text-[12px] font-[450] uppercase tracking-[0.05em]"
            style={{ color: "var(--fg-secondary, #A8A29A)" }}
          >
            Format
          </span>
          <div
            className="flex rounded-[8px] overflow-hidden border"
            style={{
              borderColor: "var(--border-subtle, #2A2724)",
            }}
            role="radiogroup"
            aria-label="Export format"
          >
            {FORMAT_OPTIONS.map((opt) => {
              const isActive = format === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="radio"
                  aria-checked={isActive}
                  data-state={isActive ? "active" : "inactive"}
                  onClick={() => setFormat(opt.value)}
                  className="flex-1 py-[8px] text-[13px] font-medium transition-colors duration-150"
                  style={{
                    backgroundColor: isActive
                      ? "var(--accent-weak, #E8833A33)"
                      : "transparent",
                    color: isActive
                      ? "var(--fg-primary, #F5F1EB)"
                      : "var(--fg-secondary, #A8A29A)",
                    borderRight:
                      opt.value === "Markdown"
                        ? "1px solid var(--border-subtle, #2A2724)"
                        : "none",
                  }}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        {/* Scope row */}
        <div className="flex items-center gap-[8px]">
          <span
            className="text-[12px] font-[450] uppercase tracking-[0.05em]"
            style={{ color: "var(--fg-secondary, #A8A29A)" }}
          >
            Scope
          </span>
          <span
            className="text-[13px]"
            style={{ color: "var(--fg-primary, #F5F1EB)" }}
          >
            This session
          </span>
        </div>

        {/* Actions */}
        <DialogFooter className="flex flex-row gap-[8px] pt-[8px] sm:flex-row sm:justify-end">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => onOpenChange(false)}
            disabled={isLoading}
            style={{
              color: "var(--fg-secondary, #A8A29A)",
              fontSize: "13px",
            }}
          >
            Cancel
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={handleCopy}
            disabled={isLoading}
            style={{
              color: "var(--fg-primary, #F5F1EB)",
              fontSize: "13px",
            }}
          >
            <Copy size={14} className="mr-[4px]" />
            Copy to Clipboard
          </Button>
          <Button
            size="sm"
            onClick={handleDownload}
            disabled={isLoading}
            style={{
              backgroundColor: "var(--accent, #E8833A)",
              color: "#fff",
              fontSize: "13px",
            }}
          >
            <Download size={14} className="mr-[4px]" />
            Download
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

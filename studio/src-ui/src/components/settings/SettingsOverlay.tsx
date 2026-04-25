/**
 * SettingsOverlay -- temporary settings dialog for Phase 5.
 *
 * Renders ModelProviders inside a Dialog overlay triggered by a gear
 * icon in the sidebar header. Phase 12 will replace this with the
 * full settings panel layout (SET-03).
 *
 * Uses the shadcn Dialog primitive for consistent modal behavior
 * (focus trap, escape dismiss, backdrop click).
 */
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { ModelProviders } from "./ModelProviders";

interface SettingsOverlayProps {
  /** Whether the dialog is open. */
  open: boolean;
  /** Callback to close the dialog. */
  onOpenChange: (open: boolean) => void;
}

export function SettingsOverlay({ open, onOpenChange }: SettingsOverlayProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="bg-[var(--color-bg-panel)] border-[var(--color-border-subtle)]"
        style={{
          maxWidth: "520px",
          maxHeight: "80vh",
          overflow: "auto",
        }}
      >
        <DialogHeader>
          <DialogTitle className="sr-only">Settings</DialogTitle>
        </DialogHeader>
        <ModelProviders />
      </DialogContent>
    </Dialog>
  );
}

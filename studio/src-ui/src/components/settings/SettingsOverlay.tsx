/**
 * SettingsOverlay -- settings dialog with tabbed navigation.
 *
 * Three tabs:
 * 1. "Models" -- BYOK provider management (Phase 5)
 * 2. "Memory" -- memory list, edit/delete, search, global toggle (Phase 9)
 * 3. "Agent" -- spend cap configuration, graceful model downgrade (Phase 10, AGT-13)
 *
 * Phase 12 will replace this with the full settings panel layout (SET-03).
 *
 * Uses the shadcn Dialog primitive for consistent modal behavior
 * (focus trap, escape dismiss, backdrop click) and shadcn Tabs for
 * section navigation.
 */
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Tabs, TabsList, TabsTrigger, TabsContent } from "@/components/ui/tabs";
import { ModelProviders } from "./ModelProviders";
import { MemorySettingsPanel } from "./MemorySettingsPanel";
import { SpendCapPanel } from "./SpendCapPanel";
import { McpSettingsPanel } from "./McpSettingsPanel";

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
          maxWidth: "640px",
          maxHeight: "80vh",
          overflow: "auto",
        }}
      >
        <DialogHeader>
          <DialogTitle className="sr-only">Settings</DialogTitle>
        </DialogHeader>
        <Tabs defaultValue="models">
          <TabsList
            className="mb-[16px]"
            style={{ backgroundColor: "var(--color-bg-raised)" }}
          >
            <TabsTrigger value="models">Models</TabsTrigger>
            <TabsTrigger value="memory">Memory</TabsTrigger>
            <TabsTrigger value="agent">Agent</TabsTrigger>
            <TabsTrigger value="mcp">MCP Servers</TabsTrigger>
          </TabsList>
          <TabsContent value="models">
            <ModelProviders />
          </TabsContent>
          <TabsContent value="memory">
            <MemorySettingsPanel />
          </TabsContent>
          <TabsContent value="agent">
            <SpendCapPanel />
          </TabsContent>
          <TabsContent value="mcp">
            <McpSettingsPanel />
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  );
}

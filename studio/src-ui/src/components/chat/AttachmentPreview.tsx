/**
 * AttachmentPreview — thumbnail and file chip row above the composer chrome.
 *
 * Reads staged attachments from useComposerStore and renders:
 * - Images: 64×64 thumbnail with hover-reveal close button
 * - Files: compact chip with filename and close button
 *
 * Renders nothing when no attachments are staged.
 * At 9/10 images: warning border to signal proximity to cap.
 */
import { X, FileText } from "lucide-react";
import { useComposerStore } from "@/stores/composer-store";
import { MAX_IMAGE_ATTACHMENTS } from "@/types/chat";

export function AttachmentPreview() {
  const attachments = useComposerStore((s) => s.attachments);
  const removeAttachment = useComposerStore((s) => s.removeAttachment);

  if (attachments.length === 0) return null;

  const imageCount = attachments.filter((a) => a.type === "image").length;
  const nearLimit = imageCount >= MAX_IMAGE_ATTACHMENTS - 1;

  return (
    <div
      className="flex flex-wrap gap-[var(--spacing-xs)] mb-[var(--spacing-xs)] px-[var(--spacing-md)]"
      style={{
        // Fade-in animation per motion contract
        animation: "fadeIn 150ms var(--ease-workhorse) both",
      }}
    >
      {attachments.map((attachment) => {
        if (attachment.type === "image") {
          return (
            <div
              key={attachment.id}
              className="relative group flex-shrink-0"
              aria-label={`Attached image: ${attachment.name}`}
            >
              <div
                className="w-16 h-16 rounded-[var(--radius-sm)] overflow-hidden border"
                style={{
                  borderColor: nearLimit
                    ? "var(--color-warning)"
                    : "var(--color-border-subtle)",
                }}
              >
                {attachment.thumbnailUrl ? (
                  <img
                    src={attachment.thumbnailUrl}
                    alt={attachment.name}
                    className="w-full h-full object-cover"
                  />
                ) : (
                  <div className="w-full h-full bg-[var(--color-bg-raised)] flex items-center justify-center">
                    <FileText className="w-5 h-5 text-[var(--color-fg-tertiary)]" />
                  </div>
                )}
              </div>
              {/* Close button — visible on group hover */}
              <button
                type="button"
                aria-label={`Remove ${attachment.name}`}
                onClick={() => removeAttachment(attachment.id)}
                className="absolute -top-1.5 -right-1.5 w-4 h-4 rounded-full bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] flex items-center justify-center opacity-0 group-hover:opacity-100 transition-opacity hover:bg-[var(--color-destructive)] hover:border-[var(--color-destructive)]"
                style={{ transitionDuration: "var(--duration-instant)" }}
              >
                <X className="w-2.5 h-2.5 text-[var(--color-fg-primary)]" />
              </button>
            </div>
          );
        }

        // File chip
        return (
          <div
            key={attachment.id}
            className="relative group flex items-center gap-[var(--spacing-xs)] bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-[var(--radius-sm)] px-[8px] py-[4px]"
            aria-label={`Attached file: ${attachment.name}`}
          >
            <FileText className="w-4 h-4 flex-shrink-0 text-[var(--color-fg-secondary)]" />
            <span className="text-[12px] font-[450] text-[var(--color-fg-primary)] max-w-[120px] truncate">
              {attachment.name}
            </span>
            <button
              type="button"
              aria-label={`Remove ${attachment.name}`}
              onClick={() => removeAttachment(attachment.id)}
              className="ml-[2px] w-3.5 h-3.5 rounded flex items-center justify-center opacity-0 group-hover:opacity-100 transition-opacity hover:text-[var(--color-destructive)]"
              style={{ transitionDuration: "var(--duration-instant)" }}
            >
              <X className="w-3 h-3" />
            </button>
          </div>
        );
      })}
    </div>
  );
}

/**
 * MessageBubble — renders a single conversation message.
 *
 * Layout rules (UI-SPEC §Chat):
 * - User messages: right-aligned, plain text (no markdown), attachments below.
 * - Assistant messages: left-aligned, full markdown via MarkdownRenderer.
 *   Streaming messages append a pulsing StreamingCaret.
 * - System messages: centered, tertiary foreground, smaller text.
 *
 * Spacing: 12px vertical padding, 16px horizontal padding per UI-SPEC.
 * Model badge: 11px / tertiary below assistant content.
 * Status indicators: 'interrupted' → warning text; 'error' → destructive text.
 */

import type { Message, Attachment } from "../../types/chat";
import { MarkdownRenderer } from "./MarkdownRenderer";
import { StreamingCaret } from "./StreamingCaret";

interface MessageBubbleProps {
  message: Message;
  /**
   * Pass true for the last assistant message when it is actively streaming.
   * Controls whether the StreamingCaret is appended.
   */
  isLastAssistant?: boolean;
}

export function MessageBubble({ message, isLastAssistant = false }: MessageBubbleProps) {
  if (message.role === "user") {
    return <UserBubble message={message} />;
  }
  if (message.role === "assistant") {
    return (
      <AssistantBubble message={message} isLastAssistant={isLastAssistant} />
    );
  }
  // system
  return <SystemBubble message={message} />;
}

// ---------------------------------------------------------------------------
// User bubble
// ---------------------------------------------------------------------------

function UserBubble({ message }: { message: Extract<Message, { role: "user" }> }) {
  return (
    <div className="flex justify-end px-[var(--spacing-md)] py-[12px]">
      <div
        className="max-w-[75%] rounded-[var(--radius-lg)] bg-[var(--color-bg-raised)] px-[var(--spacing-md)] py-[10px]"
        data-testid="message-bubble-user"
      >
        {/* Attachments row */}
        {message.attachments.length > 0 && (
          <AttachmentRow attachments={message.attachments} />
        )}
        {/* Message text — plain, no markdown (user input is untrusted) */}
        <p className="text-body text-[var(--color-fg-primary)] whitespace-pre-wrap break-words">
          {message.content}
        </p>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Assistant bubble
// ---------------------------------------------------------------------------

function AssistantBubble({
  message,
  isLastAssistant,
}: {
  message: Extract<Message, { role: "assistant" }>;
  isLastAssistant: boolean;
}) {
  const isStreaming = message.status === "streaming";
  const showCaret = isStreaming && isLastAssistant;

  return (
    <div
      className="flex justify-start px-[var(--spacing-md)] py-[12px]"
      data-testid="message-bubble-assistant"
    >
      <div className="max-w-full" style={{ maxWidth: "var(--layout-chat-max-width)" }}>
        {/* Content */}
        <div className="relative">
          <MarkdownRenderer
            content={message.content}
            isStreaming={isStreaming}
          />
          {showCaret && (
            <span className="inline">
              <StreamingCaret />
            </span>
          )}
        </div>

        {/* Status indicators */}
        {message.status === "interrupted" && (
          <p
            className="text-[12px] mt-[6px]"
            style={{ color: "var(--color-warning)" }}
          >
            Interrupted
          </p>
        )}
        {message.status === "error" && (
          <p
            className="text-[12px] mt-[6px]"
            style={{ color: "var(--color-destructive)" }}
          >
            Error generating response
          </p>
        )}

        {/* Model badge — shown once streaming is done */}
        {message.status !== "streaming" && message.model && (
          <p className="text-[11px] text-[var(--color-fg-tertiary)] mt-[6px]">
            {message.model}
          </p>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// System bubble
// ---------------------------------------------------------------------------

function SystemBubble({
  message,
}: {
  message: Extract<Message, { role: "system" }>;
}) {
  return (
    <div
      className="flex justify-center px-[var(--spacing-md)] py-[8px]"
      data-testid="message-bubble-system"
    >
      <p className="text-[11px] text-[var(--color-fg-tertiary)] text-center">
        {message.content}
      </p>
    </div>
  );
}

// ---------------------------------------------------------------------------
// AttachmentRow
// ---------------------------------------------------------------------------

function AttachmentRow({ attachments }: { attachments: Attachment[] }) {
  return (
    <div className="flex flex-wrap gap-[6px] mb-[8px]">
      {attachments.map((att) => (
        <div
          key={att.id}
          className="flex items-center gap-[4px] bg-[var(--color-bg-panel)] rounded-[var(--radius-sm)] px-[8px] py-[4px]"
        >
          {att.type === "image" && att.thumbnailUrl ? (
            <img
              src={att.thumbnailUrl}
              alt={att.name}
              className="w-[24px] h-[24px] rounded-[2px] object-cover"
            />
          ) : (
            <span className="text-[11px] text-[var(--color-fg-tertiary)]">
              📄
            </span>
          )}
          <span className="text-[12px] text-[var(--color-fg-secondary)] max-w-[120px] truncate">
            {att.name}
          </span>
        </div>
      ))}
    </div>
  );
}

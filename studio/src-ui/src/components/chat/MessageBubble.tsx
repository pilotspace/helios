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

import { useState, useMemo, memo } from "react";
import type { Message, Attachment } from "../../types/chat";
import { MarkdownRenderer } from "./MarkdownRenderer";
import { StreamingCaret } from "./StreamingCaret";
import { BranchNavigator } from "./BranchNavigator";
import { MessageActions } from "./MessageActions";
import { AutoBadge } from "./AutoBadge";
import { CitationChip } from "./CitationChip";
import { CitationExpansionPanel } from "./CitationExpansionPanel";
import { SubagentPill } from "./SubagentPill";
import { PhaseGroup } from "./PhaseGroup";
import { SkillChip } from "./SkillChip";
import { useMessageStore } from "../../stores/message-store";
import { useComposerStore } from "../../stores/composer-store";
import { useModelStore } from "../../stores/model-store";
import { useAgentStore } from "../../stores/agent-store";
import { useCitation } from "../../hooks/use-citation";
import { triggerRegenerate } from "../../hooks/use-event-stream";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";

const EMPTY_PHASE_GROUPS: never[] = [];

interface MessageBubbleProps {
  message: Message;
  /**
   * Pass true for the last assistant message when it is actively streaming.
   * Controls whether the StreamingCaret is appended.
   */
  isLastAssistant?: boolean;
}

export const MessageBubble = memo(function MessageBubble({ message, isLastAssistant = false }: MessageBubbleProps) {
  return (
    <div data-message-id={message.id}>
      {message.role === "user" ? (
        <UserBubble message={message} />
      ) : message.role === "assistant" ? (
        <AssistantBubble message={message} isLastAssistant={isLastAssistant} />
      ) : (
        <SystemBubble message={message} />
      )}
    </div>
  );
});

// ---------------------------------------------------------------------------
// User bubble
// ---------------------------------------------------------------------------

function UserBubble({ message }: { message: Extract<Message, { role: "user" }> }) {
  const [hovered, setHovered] = useState(false);
  const branchInfo = useMessageStore.getState().getBranchInfo(message.id);

  return (
    <div
      className="flex justify-end px-[var(--spacing-md)] py-[12px]"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    >
      <div
        className="relative max-w-[75%] rounded-[var(--radius-lg)] bg-[var(--color-bg-raised)] px-[var(--spacing-md)] py-[10px]"
        data-testid="message-bubble-user"
      >
        {/* Hover actions — edit button */}
        <div className="absolute right-0 -top-[32px]">
          <MessageActions
            visible={hovered}
            role="user"
            messageId={message.id}
            content={message.content}
            onEdit={(msgId, content) => {
              useComposerStore.getState().setText(content);
              useComposerStore.getState().setEditingMessageId(msgId);
            }}
          />
        </div>

        {/* Attachments row */}
        {message.attachments.length > 0 && (
          <AttachmentRow attachments={message.attachments} />
        )}
        {/* Message text — plain, no markdown (user input is untrusted) */}
        <p className="text-body text-[var(--color-fg-primary)] whitespace-pre-wrap break-words">
          {message.content}
        </p>

        {/* Branch navigation — only when message has siblings */}
        {branchInfo.total > 1 && (
          <div className="flex justify-end mt-[4px]">
            <BranchNavigator
              current={branchInfo.current}
              total={branchInfo.total}
              siblingIds={branchInfo.siblingIds}
              messageId={message.id}
              onSwitch={useMessageStore.getState().switchBranch}
            />
          </div>
        )}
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
  const [hovered, setHovered] = useState(false);
  const [citationExpanded, setCitationExpanded] = useState(false);
  const isStreaming = message.status === "streaming";
  const showCaret = isStreaming && isLastAssistant;
  const messages = useMessageStore((s) => s.messages);
  const branchInfo = useMemo(
    () => useMessageStore.getState().getBranchInfo(message.id),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [message.id, messages],
  );
  const citations = useCitation(message.id);

  // Agent surface state — subagent pills and phase groups shown in last
  // assistant bubble only (store has no per-message correlation; per-message
  // attribution requires a schema extension out of scope for 10-08).
  const subagentValues = useAgentStore((s) => s.subagents);
  const subagents = useMemo(
    () => (isLastAssistant ? Array.from(subagentValues.values()) : []),
    [isLastAssistant, subagentValues],
  );
  const allPhaseGroups = useAgentStore((s) => s.phaseGroups);
  const phaseGroups = isLastAssistant ? allPhaseGroups : EMPTY_PHASE_GROUPS;
  const activeSkillName = useAgentStore((s) => s.activeSkillName);

  return (
    <div
      className="flex justify-start px-[var(--spacing-md)] py-[12px]"
      data-testid="message-bubble-assistant"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    >
      <div className="relative max-w-full" style={{ maxWidth: "var(--layout-chat-max-width)" }}>
        {/* Hover actions — copy + regenerate */}
        <div className="absolute right-0 -top-[32px]">
          <MessageActions
            visible={hovered && !isStreaming}
            role="assistant"
            messageId={message.id}
            content={message.content}
            onRegenerate={(msgId) => {
              triggerRegenerate(msgId);
            }}
          />
        </div>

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

        {/* Subagent pills — inline at Task tool invocation points (AGT-04, AGT-05) */}
        {subagents.length > 0 && (
          <div className="flex flex-col gap-[4px] mt-[8px]">
            {subagents.map((subagent) => (
              <SubagentPill key={subagent.id} subagent={subagent} />
            ))}
          </div>
        )}

        {/* Phase-grouped tool calls (AGT-14, AGT-16) */}
        {phaseGroups.length > 0 && (
          <div className="flex flex-col gap-[6px] mt-[8px]">
            {phaseGroups.map((group) => (
              <PhaseGroup key={group.id} group={group} />
            ))}
          </div>
        )}

        {/* Citation chip — 8px below assistant reply (mt-2) */}
        {citations.length > 0 && (
          <div className="mt-2">
            <Popover open={citationExpanded} onOpenChange={setCitationExpanded}>
              <PopoverTrigger asChild>
                <div>
                  <CitationChip
                    hits={citations}
                    onExpand={() => setCitationExpanded(true)}
                  />
                </div>
              </PopoverTrigger>
              <PopoverContent
                side="bottom"
                align="start"
                sideOffset={8}
                className="p-0 border-0 bg-transparent shadow-none w-auto"
              >
                <CitationExpansionPanel
                  hits={citations}
                  open={citationExpanded}
                  onClose={() => setCitationExpanded(false)}
                />
              </PopoverContent>
            </Popover>
          </div>
        )}

        {/* Skill chip — shown on last assistant bubble when a skill is active (Phase 16) */}
        {isLastAssistant && activeSkillName && (
          <div className="mt-[6px]">
            <SkillChip skillName={activeSkillName} />
          </div>
        )}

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

        {/* Model badge — AutoBadge in Auto mode, plain model name in explicit mode */}
        {message.status !== "streaming" && message.model && (
          <AutoBadge
            modelName={message.model}
            visible={useModelStore.getState().selection.mode === "auto"}
          />
        )}
        {/* Explicit mode: show plain model name (no "Auto" prefix) */}
        {message.status !== "streaming" && message.model && useModelStore.getState().selection.mode !== "auto" && (
          <p className="text-[11px] text-[var(--color-fg-tertiary)] mt-[6px]">
            {message.model}
          </p>
        )}

        {/* Token estimate for completed messages */}
        {message.status !== "streaming" && message.content.length > 0 && (
          <span className="text-[10px] mt-[2px] block" style={{ color: "var(--color-fg-tertiary)" }}>
            ~{Math.round(message.content.split(/\s+/).length * 1.3)} tokens
          </span>
        )}

        {/* Branch navigation — only when message has siblings */}
        {branchInfo.total > 1 && (
          <div className="mt-[4px]">
            <BranchNavigator
              current={branchInfo.current}
              total={branchInfo.total}
              siblingIds={branchInfo.siblingIds}
              messageId={message.id}
              onSwitch={useMessageStore.getState().switchBranch}
            />
          </div>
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

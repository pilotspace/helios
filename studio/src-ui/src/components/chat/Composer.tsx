/**
 * Composer — primary user input surface for the chat.
 *
 * Features (per CHAT-01 + CHAT-12):
 * - Auto-grow textarea capped at 280px, then internal scroll
 * - Placeholder rotation: 3 strings on 8s interval (pauses while focused or has text)
 * - Send (accent, arrow-up) / Stop (destructive border, square) button in place
 * - Keyboard shortcuts: Cmd+Enter → send, Shift+Enter → newline, ↑ on empty → edit last
 * - Global Cmd+Shift+. → stop streaming
 * - Attach (+) → native file picker via @tauri-apps/plugin-dialog
 * - @ button → open mention menu (stub — menu wired in Wave 2)
 * - Mention chips rendered inline above textarea
 * - Backspace on empty input removes last chip
 *
 * Security mitigations (threat model):
 * - T-03-03: Auto-grow capped at 280px (layout DoS)
 * - T-03-04: File types validated against IMAGE_MIME_TYPES + FILE_EXTENSIONS allowlist
 * - T-03-05: MAX_IMAGE_ATTACHMENTS=10 enforced via addAttachment in the store
 */
import {
  useRef,
  useEffect,
  useState,
  useCallback,
  type KeyboardEvent,
} from "react";
import { ArrowUp, Square, Plus, AtSign, X, Ghost } from "lucide-react";
import { useComposerStore } from "@/stores/composer-store";
import { useStreamStore } from "@/stores/stream-store";
import { useMessageStore } from "@/stores/message-store";
import { MAX_IMAGE_ATTACHMENTS } from "@/types/chat";
import { AttachmentPreview } from "./AttachmentPreview";
import { ModelPickerPill } from "./ModelPickerPill";
import { SlashMenu } from "./SlashMenu";
import { MentionMenu } from "./MentionMenu";
import { MentionChipDisplay } from "./MentionChipDisplay";
import { useFileAttach } from "../../hooks/use-file-attach";
import { useEventStream } from "../../hooks/use-event-stream";
import { useIncognito } from "../../hooks/use-incognito";
import { useSessionStore } from "@/stores/session-store";
import { PermissionModePill } from "./PermissionModePill";
import { useContextualTip } from "@/hooks/use-contextual-tip";
import { ContextualTip } from "@/components/onboarding/ContextualTip";
import { handleScheduleCommand } from "@/lib/schedule-handler";

/** Placeholder strings that rotate on an 8-second interval. */
const PLACEHOLDERS = [
  "Describe what you want to build...",
  "Paste a screenshot, URL, or @file...",
  "Try /plan or @artifact",
] as const;

/** Max textarea height in px before internal scrolling kicks in (T-03-03). */
const MAX_TEXTAREA_HEIGHT = 280;

export function Composer() {
  const text = useComposerStore((s) => s.text);
  const setText = useComposerStore((s) => s.setText);
  const attachments = useComposerStore((s) => s.attachments);
  const mentionChips = useComposerStore((s) => s.mentionChips);
  const removeChip = useComposerStore((s) => s.removeChip);
  const canSend = useComposerStore((s) => s.canSend);
  const setMentionMenuOpen = useComposerStore((s) => s.setMentionMenuOpen);
  const setSlashMenuOpen = useComposerStore((s) => s.setSlashMenuOpen);
  const addChip = useComposerStore((s) => s.addChip);
  const reset = useComposerStore((s) => s.reset);

  const editingMessageId = useComposerStore((s) => s.editingMessageId);

  const isSlashMenuOpen = useComposerStore((s) => s.isSlashMenuOpen);
  const isMentionMenuOpen = useComposerStore((s) => s.isMentionMenuOpen);

  const streamingState = useStreamStore((s) => s.state);
  const isStreaming = streamingState === "streaming";

  const { sendMessage, stopGeneration } = useEventStream();
  const { isIncognito, toggle: toggleIncognito } = useIncognito();
  const { canShowTip, showTip, activeTips, onDismiss: dismissTip } = useContextualTip();

  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const composerWrapperRef = useRef<HTMLDivElement>(null);
  const [isFocused, setIsFocused] = useState(false);
  const [placeholderIndex, setPlaceholderIndex] = useState(0);
  /** Tracks whether the mention menu was opened via `@artifact:` trigger. */
  const [mentionInitialCategory, setMentionInitialCategory] = useState<"artifacts" | null>(null);

  // ---------------------------------------------------------------------------
  // Auto-grow textarea
  // ---------------------------------------------------------------------------
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    // Set height to auto first so it shrinks when text is deleted
    el.style.height = "auto";
    const newHeight = Math.min(el.scrollHeight, MAX_TEXTAREA_HEIGHT);
    el.style.height = `${newHeight}px`;
    el.style.overflowY = el.scrollHeight > MAX_TEXTAREA_HEIGHT ? "auto" : "hidden";
  }, [text]);

  // ---------------------------------------------------------------------------
  // Placeholder rotation — pauses while focused or text is non-empty
  // ---------------------------------------------------------------------------
  useEffect(() => {
    if (isFocused || text !== "") return;
    const timer = setInterval(() => {
      setPlaceholderIndex((i) => (i + 1) % PLACEHOLDERS.length);
    }, 8000);
    return () => clearInterval(timer);
  }, [isFocused, text]);

  // ---------------------------------------------------------------------------
  // Global Cmd+Shift+. → stop streaming via IPC CancellationToken
  // ---------------------------------------------------------------------------
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.metaKey && e.shiftKey && e.key === ".") {
        e.preventDefault();
        void stopGeneration();
      }
    };
    window.addEventListener("keydown", handler as unknown as EventListener);
    return () =>
      window.removeEventListener("keydown", handler as unknown as EventListener);
  }, [stopGeneration]);

  // ---------------------------------------------------------------------------
  // Global Shift+Tab → cycle permission mode (AGT-01, Plan 10-06)
  // Inline useEffect per plan spec — NOT wired via use-keyboard-shortcuts.ts
  // (that file is owned exclusively by Plan 10-11 to avoid file conflicts).
  // Does not interfere with standard Tab navigation: Shift+Tab only advances the
  // permission mode cycle; it does not prevent focus movement in non-input contexts.
  // ---------------------------------------------------------------------------
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.shiftKey && e.key === "Tab") {
        e.preventDefault();
        useSessionStore.getState().cyclePermissionMode();
      }
    };
    window.addEventListener("keydown", handler as unknown as EventListener);
    return () =>
      window.removeEventListener("keydown", handler as unknown as EventListener);
  }, []);

  // ---------------------------------------------------------------------------
  // Send handler — adds user message then streams via IPC
  // ---------------------------------------------------------------------------
  const handleSend = useCallback(async () => {
    const store = useComposerStore.getState();
    if (!store.text.trim() && store.attachments.length === 0) return;

    // When in edit mode, dispatch editMessage instead of addUserMessage (B2 fix)
    if (store.editingMessageId) {
      useMessageStore.getState().editMessage(store.editingMessageId, store.text);
      reset(); // Clears text, attachments, AND editingMessageId
      return; // Do NOT send to backend as a new message
    }

    const userContent = store.text;

    // Intercept /schedule command — parse time, create task, show toast
    if (handleScheduleCommand(userContent)) {
      reset();
      return;
    }

    // /btw — ephemeral question: send to model but don't persist in session history
    if (/^\/btw\s/i.test(userContent)) {
      const question = userContent.replace(/^\/btw\s+/i, "").trim();
      if (!question) { reset(); return; }
      reset();
      await sendMessage(question);
      return;
    }

    useMessageStore.getState().addUserMessage(
      store.text,
      store.attachments,
      store.mentionChips,
    );
    reset();
    // Wire IPC send_message — useEventStream handles channel + 24ms batching
    await sendMessage(userContent);
  }, [reset, sendMessage]);

  // ---------------------------------------------------------------------------
  // Stop handler — cancel via IPC CancellationToken
  // ---------------------------------------------------------------------------
  const handleStop = useCallback(async () => {
    await stopGeneration();
  }, [stopGeneration]);

  // ---------------------------------------------------------------------------
  // Keyboard shortcuts
  // ---------------------------------------------------------------------------
  const handleKeyDown = useCallback(
    (e: KeyboardEvent<HTMLTextAreaElement>) => {
      // Escape cancels edit mode (B2 fix)
      if (e.key === "Escape" && editingMessageId) {
        e.preventDefault();
        useComposerStore.getState().setEditingMessageId(null);
        useComposerStore.getState().setText("");
        return;
      }

      if (e.key === "Enter" && e.metaKey && !e.shiftKey) {
        e.preventDefault();
        if (!isStreaming) handleSend();
        return;
      }

      if (e.key === "Enter" && e.shiftKey) {
        // Allow default — inserts newline
        return;
      }

      if (e.key === "Enter" && !e.metaKey && !e.shiftKey) {
        // Plain Enter also inserts newline (send is Cmd+Enter only)
        return;
      }

      // Ctrl+S — stash/restore prompt draft
      if ((e.ctrlKey || e.metaKey) && e.key === "s") {
        e.preventDefault();
        useComposerStore.getState().toggleStash();
        return;
      }

      // ↑/↓ — cycle through user message history when composer is empty or already navigating
      if (e.key === "ArrowUp" && attachments.length === 0 && mentionChips.length === 0) {
        const userMessages = useMessageStore.getState().messages.filter((m) => m.role === "user");
        if (userMessages.length === 0) return;

        const store = useComposerStore.getState();
        const curIdx = store.historyIndex;
        const nextIdx = curIdx === -1 ? userMessages.length - 1 : Math.max(0, curIdx - 1);
        const msg = userMessages[nextIdx];
        if (msg) {
          e.preventDefault();
          store.setHistoryIndex(nextIdx);
          setText(msg.content);
          requestAnimationFrame(() => {
            const el = textareaRef.current;
            if (el) el.setSelectionRange(msg.content.length, msg.content.length);
          });
        }
        return;
      }

      if (e.key === "ArrowDown" && useComposerStore.getState().historyIndex >= 0) {
        const userMessages = useMessageStore.getState().messages.filter((m) => m.role === "user");
        const store = useComposerStore.getState();
        const nextIdx = store.historyIndex + 1;
        if (nextIdx >= userMessages.length) {
          e.preventDefault();
          store.setHistoryIndex(-1);
          setText("");
        } else {
          const msg = userMessages[nextIdx];
          if (msg) {
            e.preventDefault();
            store.setHistoryIndex(nextIdx);
            setText(msg.content);
          }
        }
        return;
      }

      if (e.key === "/" && text === "") {
        // Allow "/" to be typed first, then open menu on next tick (03-05)
        setTimeout(() => setSlashMenuOpen(true), 0);
        return;
      }

      if (e.key === "Backspace" && text === "" && mentionChips.length > 0) {
        // Backspace on empty input removes last chip
        const lastChip = mentionChips[mentionChips.length - 1];
        if (lastChip) removeChip(lastChip.id);
        return;
      }
    },
    [
      isStreaming,
      text,
      attachments.length,
      mentionChips,
      editingMessageId,
      handleSend,
      setText,
      setSlashMenuOpen,
      removeChip,
    ],
  );

  // ---------------------------------------------------------------------------
  // onChange handler — also detects "@" to open mention menu
  // ---------------------------------------------------------------------------
  const handleChange = useCallback(
    (e: React.ChangeEvent<HTMLTextAreaElement>) => {
      const newValue = e.target.value;
      setText(newValue);
      // Detect @artifact: trigger -- auto-open mention menu with Artifacts pre-selected
      if (newValue.endsWith("@artifact:") && newValue.length > (text?.length ?? 0)) {
        setMentionInitialCategory("artifacts");
        setMentionMenuOpen(true);
        return;
      }
      // Open mention menu when "@" is typed (deferred via onChange to ensure character is inserted)
      if (newValue.endsWith("@") && newValue.length > (text?.length ?? 0)) {
        setMentionInitialCategory(null);
        setMentionMenuOpen(true);
        // tip-at-mention: show on first "@" typed
        if (canShowTip("tip-at-mention")) showTip("tip-at-mention");
      }

      // tip-slash-menu: show on first "/" typed
      if (newValue.endsWith("/") && newValue.length > (text?.length ?? 0)) {
        if (canShowTip("tip-slash-menu")) showTip("tip-slash-menu");
      }
    },
    [setText, setMentionMenuOpen, text, canShowTip, showTip],
  );

  // ---------------------------------------------------------------------------
  // File attachment — useFileAttach hook (03-07)
  // Handles paste, drag-drop, and file picker with validation + PDF extraction.
  // ---------------------------------------------------------------------------
  const { handlePaste, handleDragOver, handleDrop, openFilePicker } = useFileAttach();

  // ---------------------------------------------------------------------------
  // Derived state
  // ---------------------------------------------------------------------------
  const isSendable = canSend();
  const placeholder = PLACEHOLDERS[placeholderIndex] ?? PLACEHOLDERS[0];
  const hasFocusBorder = isFocused || text !== "" || attachments.length > 0;

  return (
    <div className="mx-auto w-full px-[var(--spacing-md)] pb-[var(--spacing-lg)]" style={{ maxWidth: "768px" }}>
      {/* Attachment preview sits ABOVE the composer chrome */}
      <AttachmentPreview />

      {/* Slash command menu — anchored to the composer wrapper */}
      <SlashMenu
        open={isSlashMenuOpen}
        onClose={() => {
          setSlashMenuOpen(false);
          textareaRef.current?.focus();
        }}
        onSelect={(cmd) => {
          // Dispatch slash command actions
          if (cmd.id === "incognito") {
            toggleIncognito();
          }
          if (cmd.id === "schedule") {
            useComposerStore.getState().setText("/schedule ");
            setSlashMenuOpen(false);
            textareaRef.current?.focus();
            return;
          }
          if (cmd.id === "btw") {
            useComposerStore.getState().setText("/btw ");
            setSlashMenuOpen(false);
            textareaRef.current?.focus();
            return;
          }
          // Clear "/" prefix and close menu
          useComposerStore.getState().setText("");
          setSlashMenuOpen(false);
          textareaRef.current?.focus();
        }}
        anchorRef={composerWrapperRef}
      />

      {/* @mention menu — anchored to the composer wrapper (03-06, 07-07 artifact picker) */}
      <MentionMenu
        open={isMentionMenuOpen}
        onClose={() => {
          setMentionMenuOpen(false);
          // Remove the "@artifact:" or "@" trigger that opened the menu
          const currentText = useComposerStore.getState().text;
          if (currentText.endsWith("@artifact:")) {
            useComposerStore.getState().setText(currentText.slice(0, -"@artifact:".length));
          } else if (currentText.endsWith("@")) {
            useComposerStore.getState().setText(currentText.slice(0, -1));
          }
          setMentionInitialCategory(null);
          textareaRef.current?.focus();
        }}
        onSelect={(chip) => {
          addChip(chip);
          setMentionMenuOpen(false);
          // Remove the "@artifact:" or "@" trigger from text
          const currentText = useComposerStore.getState().text;
          if (currentText.endsWith("@artifact:")) {
            useComposerStore.getState().setText(currentText.slice(0, -"@artifact:".length));
          } else if (currentText.endsWith("@")) {
            useComposerStore.getState().setText(currentText.slice(0, -1));
          }
          setMentionInitialCategory(null);
          textareaRef.current?.focus();
        }}
        anchorRef={composerWrapperRef}
        initialCategory={mentionInitialCategory}
      />

      {/* Composer chrome — drag-drop target (03-07); position:relative for contextual tip anchoring */}
      <div
        ref={composerWrapperRef}
        className="relative flex flex-col"
        onDrop={(e) => handleDrop(e.nativeEvent)}
        onDragOver={(e) => handleDragOver(e.nativeEvent)}
        style={{
          background: isIncognito ? "var(--color-incognito-tint)" : "var(--color-bg-deep)",
          border: `1px solid ${(isIncognito || hasFocusBorder) ? "var(--color-border-strong)" : "var(--color-border-subtle)"}`,
          borderRadius: "var(--layout-composer-radius)",
          minHeight: "64px",
          transition: "border-color 150ms var(--ease-workhorse), background-color 150ms var(--ease-workhorse)",
        }}
      >
        {/* Editing indicator — shown when in edit-to-branch mode (B2 fix) */}
        {editingMessageId !== null && (
          <div
            className="flex items-center gap-[6px] border-b border-[var(--color-border-subtle)]"
            style={{ height: "28px", padding: `0 var(--spacing-md)` }}
          >
            <span
              className="text-[var(--color-fg-secondary)]"
              style={{ fontSize: "12px", lineHeight: 1 }}
            >
              Editing message
            </span>
            <button
              type="button"
              aria-label="Cancel editing"
              onClick={() => {
                useComposerStore.getState().setEditingMessageId(null);
                useComposerStore.getState().setText("");
              }}
              className="flex items-center justify-center w-[20px] h-[20px] rounded-[var(--radius-sm)] text-[var(--color-fg-tertiary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] transition-colors"
              style={{ transitionDuration: "var(--duration-instant)" }}
            >
              <X size={14} strokeWidth={2} />
            </button>
          </div>
        )}

        {/* Mention chip row — MentionChipDisplay (03-06) */}
        <MentionChipDisplay chips={mentionChips} onRemove={removeChip} />

        {/* Context budget stub bar — visible when chips.length >= 3 (Phase 3 proxy) */}
        {mentionChips.length >= 3 && (
          <div
            className="mx-[var(--spacing-md)] h-[2px] rounded-full mb-[2px]"
            style={{
              background:
                mentionChips.length >= 8
                  ? "var(--color-destructive)"
                  : mentionChips.length >= 5
                  ? "var(--color-warning, oklch(75% 0.15 80))"
                  : "var(--color-fg-tertiary)",
              opacity: 0.6,
            }}
            aria-label={`Context budget: ${mentionChips.length} items attached`}
            role="progressbar"
            aria-valuenow={mentionChips.length}
            aria-valuemin={0}
            aria-valuemax={10}
          />
        )}

        {/* Contextual tips — tip-slash-menu and tip-at-mention */}
        {activeTips.has("tip-slash-menu") && (
          <div style={{ position: "absolute", bottom: "calc(100% + 8px)", left: "var(--spacing-md)", zIndex: 10 }}>
            <ContextualTip
              id="tip-slash-menu"
              body="Type / to access commands like /plan, /remember, and /diff."
              onDismiss={() => dismissTip("tip-slash-menu")}
            />
          </div>
        )}
        {activeTips.has("tip-at-mention") && (
          <div style={{ position: "absolute", bottom: "calc(100% + 8px)", left: "var(--spacing-md)", zIndex: 10 }}>
            <ContextualTip
              id="tip-at-mention"
              body="Use @ to attach files, past artifacts, or memory to your message."
              onDismiss={() => dismissTip("tip-at-mention")}
            />
          </div>
        )}

        {/* Textarea row — paste handler wired for image/file paste (03-07) */}
        <textarea
          ref={textareaRef}
          value={text}
          onChange={handleChange}
          onKeyDown={handleKeyDown}
          onPaste={(e) => handlePaste(e.nativeEvent)}
          onFocus={() => setIsFocused(true)}
          onBlur={() => setIsFocused(false)}
          placeholder={placeholder}
          aria-label="Message Helios"
          aria-multiline="true"
          aria-describedby={
            activeTips.has("tip-slash-menu")
              ? "tooltip-tip-slash-menu"
              : activeTips.has("tip-at-mention")
              ? "tooltip-tip-at-mention"
              : undefined
          }
          rows={1}
          className="w-full resize-none border-none outline-none text-[var(--color-fg-primary)] placeholder:text-[var(--color-fg-tertiary)]"
          style={{
            background: "transparent",
            fontFamily: "var(--font-sans)",
            fontSize: "inherit",
            lineHeight: "inherit",
            padding: `12px var(--spacing-md)`,
            // Height controlled by auto-grow effect
            overflowY: "hidden",
          }}
        />

        {/* Bottom controls row */}
        <div
          className="flex items-center justify-between"
          style={{ padding: `0 var(--spacing-md) 12px` }}
        >
          {/* Left controls */}
          <div className="flex items-center gap-[var(--spacing-xs)]">
            {/* Incognito indicator — ghost icon + label (MEM-S02) */}
            {isIncognito && (
              <div
                className="flex items-center gap-1"
                style={{
                  animation: "fadeIn 120ms ease-out forwards",
                  opacity: 0,
                }}
              >
                <Ghost className="w-4 h-4 text-[var(--color-fg-secondary)]" />
                <span
                  className="text-[var(--color-fg-secondary)]"
                  style={{ fontSize: "12px", fontWeight: 450 }}
                >
                  Incognito
                </span>
              </div>
            )}

            {/* Stash indicator — shows when a prompt is stashed (Ctrl+S) */}
            {useComposerStore((s) => s.stashedText) !== null && (
              <button
                onClick={() => useComposerStore.getState().toggleStash()}
                className="flex items-center gap-1 text-[12px] font-[450] px-[6px] py-[2px] rounded-[4px] border transition-colors"
                style={{
                  color: "#E0B050",
                  borderColor: "#E0B05040",
                  background: "#E0B05010",
                }}
                title="Prompt stashed. Click or Ctrl+S to restore."
                aria-label="Restore stashed prompt"
              >
                Stashed
              </button>
            )}

            {/* Attach (+) button — wired to useFileAttach (03-07) */}
            <button
              type="button"
              aria-label={
                attachments.filter((a) => a.type === "image").length >= MAX_IMAGE_ATTACHMENTS
                  ? "10 images attached — the limit per message"
                  : "Attach file or image"
              }
              onClick={openFilePicker}
              disabled={attachments.filter((a) => a.type === "image").length >= MAX_IMAGE_ATTACHMENTS}
              className="w-8 h-8 rounded-[var(--radius-sm)] flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] transition-colors disabled:opacity-40 disabled:cursor-not-allowed"
              style={{ transitionDuration: "var(--duration-instant)" }}
            >
              <Plus className="w-[18px] h-[18px]" />
            </button>

            {/* @ mention trigger */}
            <button
              type="button"
              aria-label="Mention a file, URL, or artifact"
              onClick={() => setMentionMenuOpen(true)}
              className="w-8 h-8 rounded-[var(--radius-sm)] flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)] transition-colors"
              style={{ transitionDuration: "var(--duration-instant)" }}
            >
              <AtSign className="w-[18px] h-[18px]" />
            </button>
          </div>

          {/* Right controls */}
          <div className="flex items-center gap-[var(--spacing-xs)]">
            {/* Permission mode pill — bottom-right of composer, 8px gap from send button (AGT-01, 10-06) */}
            <PermissionModePill />

            <ModelPickerPill />

            {/* Send / Stop button — 40×40px accent circle */}
            {isStreaming ? (
              <button
                type="button"
                aria-label="Stop generation"
                onClick={handleStop}
                className="w-10 h-10 rounded-full flex items-center justify-center transition-all"
                style={{
                  backgroundColor: "var(--color-bg-raised)",
                  border: `1px solid var(--color-destructive)`,
                  transitionDuration: "var(--duration-instant)",
                  transitionTimingFunction: "var(--ease-workhorse)",
                }}
              >
                <Square className="w-4 h-4 text-[var(--color-destructive)]" />
              </button>
            ) : (
              <button
                type="button"
                aria-label="Send message"
                onClick={handleSend}
                disabled={!isSendable}
                className="w-10 h-10 rounded-full flex items-center justify-center transition-all disabled:opacity-40 disabled:cursor-not-allowed"
                style={{
                  backgroundColor: isSendable
                    ? "var(--color-accent)"
                    : "var(--color-bg-raised)",
                  transitionDuration: "var(--duration-instant)",
                  transitionTimingFunction: "var(--ease-workhorse)",
                }}
              >
                <ArrowUp
                  className="w-4 h-4"
                  style={{ color: isSendable ? "white" : "var(--color-fg-tertiary)" }}
                />
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

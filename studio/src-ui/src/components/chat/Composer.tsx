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
import { ArrowUp, Square, Plus, AtSign } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { useComposerStore } from "@/stores/composer-store";
import { useStreamStore } from "@/stores/stream-store";
import { useMessageStore } from "@/stores/message-store";
import { IMAGE_MIME_TYPES, FILE_EXTENSIONS } from "@/types/chat";
import { AttachmentPreview } from "./AttachmentPreview";
import { ModelPickerPill } from "./ModelPickerPill";
import { SlashMenu } from "./SlashMenu";
import { MentionMenu } from "./MentionMenu";
import { MentionChipDisplay } from "./MentionChipDisplay";
import { useEventStream } from "../../hooks/use-event-stream";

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
  const addAttachment = useComposerStore((s) => s.addAttachment);
  const setMentionMenuOpen = useComposerStore((s) => s.setMentionMenuOpen);
  const setSlashMenuOpen = useComposerStore((s) => s.setSlashMenuOpen);
  const addChip = useComposerStore((s) => s.addChip);
  const reset = useComposerStore((s) => s.reset);

  const isSlashMenuOpen = useComposerStore((s) => s.isSlashMenuOpen);
  const isMentionMenuOpen = useComposerStore((s) => s.isMentionMenuOpen);

  const streamingState = useStreamStore((s) => s.state);
  const isStreaming = streamingState === "streaming";

  const { sendMessage, stopGeneration } = useEventStream();

  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const composerWrapperRef = useRef<HTMLDivElement>(null);
  const [isFocused, setIsFocused] = useState(false);
  const [placeholderIndex, setPlaceholderIndex] = useState(0);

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
  // Send handler — adds user message then streams via IPC
  // ---------------------------------------------------------------------------
  const handleSend = useCallback(async () => {
    const store = useComposerStore.getState();
    if (!store.text.trim() && store.attachments.length === 0) return;
    const userContent = store.text;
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

      if (e.key === "ArrowUp" && text === "" && attachments.length === 0 && mentionChips.length === 0) {
        // Populate with last user message for edit (CHAT-12)
        const messages = useMessageStore.getState().messages;
        for (let i = messages.length - 1; i >= 0; i--) {
          const msg = messages[i];
          if (msg && msg.role === "user") {
            setText(msg.content);
            // Move cursor to end after render
            requestAnimationFrame(() => {
              const el = textareaRef.current;
              if (el) {
                el.setSelectionRange(msg.content.length, msg.content.length);
              }
            });
            break;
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
      // Open mention menu when "@" is typed (deferred via onChange to ensure character is inserted)
      if (newValue.endsWith("@") && newValue.length > (text?.length ?? 0)) {
        setMentionMenuOpen(true);
      }
    },
    [setText, setMentionMenuOpen, text],
  );

  // ---------------------------------------------------------------------------
  // File picker — T-03-04: validate mimeType against allowlist
  // ---------------------------------------------------------------------------
  const handleAttach = useCallback(async () => {
    try {
      const selected = await open({
        multiple: true,
        filters: [
          {
            name: "Images & Documents",
            extensions: [
              "jpg",
              "jpeg",
              "png",
              "gif",
              "webp",
              ...FILE_EXTENSIONS,
            ],
          },
        ],
      });

      if (!selected) return;

      const files = Array.isArray(selected) ? selected : [selected];

      for (const filePath of files) {
        // Derive the type from file extension
        const ext = filePath.split(".").pop()?.toLowerCase() ?? "";
        const isImage = ["jpg", "jpeg", "png", "gif", "webp"].includes(ext);
        const mimeType = isImage
          ? (`image/${ext === "jpg" ? "jpeg" : ext}` as string)
          : "application/octet-stream";

        // T-03-04: validate mimeType for images against allowlist
        if (isImage && !IMAGE_MIME_TYPES.includes(mimeType as (typeof IMAGE_MIME_TYPES)[number])) {
          continue; // Skip disallowed types silently
        }

        // T-03-04: validate extension for files
        if (!isImage && !FILE_EXTENSIONS.includes(ext as (typeof FILE_EXTENSIONS)[number])) {
          continue;
        }

        const fileName = filePath.split("/").pop() ?? filePath;
        addAttachment({
          id: crypto.randomUUID(),
          type: isImage ? "image" : "file",
          name: fileName,
          size: 0, // Real size requires fs.stat — wired in Wave 2
          mimeType,
        });
      }
    } catch {
      // User cancelled dialog or permission denied — no-op
    }
  }, [addAttachment]);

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
        onSelect={() => {
          // Phase 3 stub: clear "/" prefix and close
          useComposerStore.getState().setText("");
          setSlashMenuOpen(false);
          textareaRef.current?.focus();
        }}
        anchorRef={composerWrapperRef}
      />

      {/* @mention menu — anchored to the composer wrapper (03-06) */}
      <MentionMenu
        open={isMentionMenuOpen}
        onClose={() => {
          setMentionMenuOpen(false);
          // Remove the "@" that triggered the menu per UI-SPEC
          const currentText = useComposerStore.getState().text;
          if (currentText.endsWith("@")) {
            useComposerStore.getState().setText(currentText.slice(0, -1));
          }
          textareaRef.current?.focus();
        }}
        onSelect={(chip) => {
          addChip(chip);
          setMentionMenuOpen(false);
          // Remove the "@" trigger from text
          const currentText = useComposerStore.getState().text;
          if (currentText.endsWith("@")) {
            useComposerStore.getState().setText(currentText.slice(0, -1));
          }
          textareaRef.current?.focus();
        }}
        anchorRef={composerWrapperRef}
      />

      {/* Composer chrome */}
      <div
        ref={composerWrapperRef}
        className="relative flex flex-col"
        style={{
          background: "var(--color-bg-deep)",
          border: `1px solid ${hasFocusBorder ? "var(--color-border-strong)" : "var(--color-border-subtle)"}`,
          borderRadius: "var(--layout-composer-radius)",
          minHeight: "64px",
          transition: `border-color var(--duration-instant) var(--ease-workhorse)`,
        }}
      >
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

        {/* Textarea row */}
        <textarea
          ref={textareaRef}
          value={text}
          onChange={handleChange}
          onKeyDown={handleKeyDown}
          onFocus={() => setIsFocused(true)}
          onBlur={() => setIsFocused(false)}
          placeholder={placeholder}
          aria-label="Message Helios"
          aria-multiline="true"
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
            {/* Attach (+) button */}
            <button
              type="button"
              aria-label="Attach file or image"
              onClick={handleAttach}
              disabled={attachments.filter((a) => a.type === "image").length >= 10}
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

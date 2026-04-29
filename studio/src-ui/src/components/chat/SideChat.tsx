/**
 * SideChat — lightweight branched conversation panel (⌘+;).
 *
 * Opens as a right-side sheet. Forks the active session on open so
 * the side conversation inherits context but doesn't pollute the
 * main thread. Supports real message sending via IPC.
 *
 * Matches Claude Code Desktop's ⌘+; side chat pattern.
 * GAP-A1 competitive gap closure.
 */

import { useState, useRef, useEffect, useCallback } from "react";
import { X, MessageSquarePlus, Send, Loader2 } from "lucide-react";
import { Channel } from "@tauri-apps/api/core";
import { useSessionStore } from "../../stores/session-store";
import type { StudioEvent } from "../../ipc/bindings";

interface SideChatMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
}

export function SideChat() {
  const sideChatSessionId = useSessionStore((s) => s.sideChatSessionId);
  const closeSideChat = useSessionStore((s) => s.closeSideChat);

  const [messages, setMessages] = useState<SideChatMessage[]>([]);
  const [input, setInput] = useState("");
  const [streaming, setStreaming] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (sideChatSessionId) {
      setMessages([]);
      setInput("");
      setTimeout(() => inputRef.current?.focus(), 100);
    }
  }, [sideChatSessionId]);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [messages]);

  const handleSend = useCallback(async () => {
    if (!input.trim() || !sideChatSessionId || streaming) return;

    const userMsg: SideChatMessage = {
      id: crypto.randomUUID(),
      role: "user",
      content: input.trim(),
    };
    const assistantId = crypto.randomUUID();
    const assistantMsg: SideChatMessage = {
      id: assistantId,
      role: "assistant",
      content: "",
    };

    setMessages((prev) => [...prev, userMsg, assistantMsg]);
    setInput("");
    setStreaming(true);

    try {
      const { commands } = await import("../../ipc/bindings");
      const channel = new Channel<StudioEvent>();

      channel.onmessage = (event: StudioEvent) => {
        if (event.type === "token_chunk") {
          setMessages((prev) =>
            prev.map((m) =>
              m.id === assistantId
                ? { ...m, content: m.content + event.text }
                : m,
            ),
          );
        } else if (
          event.type === "phase_complete" ||
          event.type === "error"
        ) {
          setStreaming(false);
        }
      };

      const result = await commands.sendMessage(
        userMsg.content,
        sideChatSessionId,
        null,
        null,
        false,
        channel,
      );
      if (result.status === "error") {
        setStreaming(false);
      }
    } catch {
      setStreaming(false);
      setMessages((prev) =>
        prev.map((m) =>
          m.id === assistantId
            ? { ...m, content: "(Failed to get response)" }
            : m,
        ),
      );
    }
  }, [input, sideChatSessionId, streaming]);

  if (!sideChatSessionId) return null;

  return (
    <div
      className="fixed top-[var(--layout-title-bar)] right-0 bottom-0 flex flex-col z-50"
      style={{
        width: "380px",
        background: "var(--color-bg-panel)",
        borderLeft: "1px solid var(--color-border-subtle)",
        boxShadow: "-4px 0 16px rgba(0, 0, 0, 0.2)",
      }}
      role="complementary"
      aria-label="Side chat"
    >
      {/* Header */}
      <div
        className="flex items-center gap-2 px-3 shrink-0"
        style={{
          height: "40px",
          borderBottom: "1px solid var(--color-border-subtle)",
        }}
      >
        <MessageSquarePlus
          size={14}
          style={{ color: "var(--color-fg-secondary)" }}
        />
        <span
          className="flex-1 font-sans"
          style={{
            fontSize: "13px",
            fontWeight: 500,
            color: "var(--color-fg-primary)",
          }}
        >
          Side Chat
        </span>
        <span
          className="font-mono"
          style={{ fontSize: "10px", color: "var(--color-fg-tertiary)" }}
        >
          ⌘;
        </span>
        <button
          onClick={closeSideChat}
          className="flex items-center justify-center w-6 h-6 rounded hover:bg-[var(--color-bg-raised)]"
          aria-label="Close side chat"
        >
          <X size={14} style={{ color: "var(--color-fg-secondary)" }} />
        </button>
      </div>

      {/* Message list */}
      <div ref={scrollRef} className="flex-1 overflow-y-auto px-3 py-3">
        {messages.length === 0 ? (
          <div className="flex flex-col items-center justify-center h-full gap-2">
            <MessageSquarePlus
              size={24}
              style={{ color: "var(--color-fg-tertiary)" }}
            />
            <p
              className="text-center font-sans"
              style={{
                fontSize: "12px",
                color: "var(--color-fg-tertiary)",
                maxWidth: "240px",
                lineHeight: 1.5,
              }}
            >
              Ask a follow-up question without affecting the main thread.
            </p>
          </div>
        ) : (
          messages.map((msg) => (
            <div
              key={msg.id}
              className="mb-3"
              style={{
                textAlign: msg.role === "user" ? "right" : "left",
              }}
            >
              <div
                className="inline-block rounded-lg px-3 py-2"
                style={{
                  maxWidth: "90%",
                  fontSize: "13px",
                  lineHeight: 1.5,
                  background:
                    msg.role === "user"
                      ? "var(--color-accent-weak)"
                      : "var(--color-bg-raised)",
                  color: "var(--color-fg-primary)",
                  whiteSpace: "pre-wrap",
                  wordBreak: "break-word",
                }}
              >
                {msg.content || (
                  <Loader2
                    size={14}
                    className="animate-spin"
                    style={{ color: "var(--color-fg-tertiary)" }}
                  />
                )}
              </div>
            </div>
          ))
        )}
      </div>

      {/* Composer */}
      <div
        className="shrink-0 px-3 pb-3"
        style={{
          borderTop: "1px solid var(--color-border-subtle)",
          paddingTop: "12px",
        }}
      >
        <div
          className="flex items-end gap-2 rounded-lg px-3 py-2"
          style={{
            background: "var(--color-bg-deep)",
            border: "1px solid var(--color-border-subtle)",
          }}
        >
          <textarea
            ref={inputRef}
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                e.preventDefault();
                void handleSend();
              }
            }}
            placeholder="Ask a side question..."
            rows={1}
            className="flex-1 bg-transparent resize-none outline-none font-sans"
            style={{
              fontSize: "13px",
              color: "var(--color-fg-primary)",
              lineHeight: 1.5,
              maxHeight: "80px",
            }}
            disabled={streaming}
          />
          <button
            onClick={() => void handleSend()}
            disabled={!input.trim() || streaming}
            className="flex items-center justify-center w-7 h-7 rounded-md shrink-0 transition-colors"
            style={{
              background:
                input.trim() && !streaming
                  ? "var(--color-accent)"
                  : "var(--color-bg-raised)",
              cursor:
                input.trim() && !streaming ? "pointer" : "not-allowed",
            }}
            aria-label="Send message"
          >
            {streaming ? (
              <Loader2
                size={14}
                className="animate-spin"
                style={{ color: "var(--color-fg-tertiary)" }}
              />
            ) : (
              <Send
                size={14}
                style={{
                  color: input.trim()
                    ? "white"
                    : "var(--color-fg-tertiary)",
                }}
              />
            )}
          </button>
        </div>
      </div>
    </div>
  );
}

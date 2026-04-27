import { useState, useCallback, useEffect } from "react";
import { useMessageStore } from "../stores/message-store";

interface ChatSearchMatch {
  messageId: string;
  index: number;
}

interface ChatSearchState {
  isOpen: boolean;
  query: string;
  matches: ChatSearchMatch[];
  currentIndex: number;
  setQuery: (q: string) => void;
  nextMatch: () => void;
  prevMatch: () => void;
  open: () => void;
  close: () => void;
}

export function useChatSearch(): ChatSearchState {
  const [isOpen, setIsOpen] = useState(false);
  const [query, setQueryRaw] = useState("");
  const [matches, setMatches] = useState<ChatSearchMatch[]>([]);
  const [currentIndex, setCurrentIndex] = useState(0);

  const messages = useMessageStore((s) => s.messages);

  const setQuery = useCallback((q: string) => {
    setQueryRaw(q);
    setCurrentIndex(0);
  }, []);

  useEffect(() => {
    if (!query.trim()) {
      setMatches([]);
      return;
    }
    const lowerQ = query.toLowerCase();
    const found: ChatSearchMatch[] = [];
    for (const msg of messages) {
      const content = msg.role === "user" || msg.role === "assistant" ? msg.content : "";
      if (typeof content === "string" && content.toLowerCase().includes(lowerQ)) {
        found.push({ messageId: msg.id, index: found.length });
      }
    }
    setMatches(found);
    if (found.length > 0) {
      setCurrentIndex((prev) => Math.min(prev, found.length - 1));
    }
  }, [query, messages]);

  useEffect(() => {
    const prev = document.querySelector("[data-search-highlight]");
    if (prev) prev.removeAttribute("data-search-highlight");

    if (matches.length === 0 || !isOpen) return;
    const match = matches[currentIndex];
    if (!match) return;
    const el = document.querySelector(`[data-message-id="${match.messageId}"]`);
    if (el) {
      el.setAttribute("data-search-highlight", "true");
      el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [currentIndex, matches, isOpen]);

  const nextMatch = useCallback(() => {
    setCurrentIndex((prev) => (matches.length === 0 ? 0 : (prev + 1) % matches.length));
  }, [matches.length]);

  const prevMatch = useCallback(() => {
    setCurrentIndex((prev) => (matches.length === 0 ? 0 : (prev - 1 + matches.length) % matches.length));
  }, [matches.length]);

  const open = useCallback(() => setIsOpen(true), []);
  const close = useCallback(() => {
    setIsOpen(false);
    setQueryRaw("");
    setMatches([]);
    setCurrentIndex(0);
    const prev = document.querySelector("[data-search-highlight]");
    if (prev) prev.removeAttribute("data-search-highlight");
  }, []);

  return { isOpen, query, matches, currentIndex, setQuery, nextMatch, prevMatch, open, close };
}

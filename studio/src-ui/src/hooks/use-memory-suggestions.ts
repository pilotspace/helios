import { useState, useEffect } from "react";
import { useSessionStore } from "../stores/session-store";

interface MemorySuggestion {
  text: string;
  source: "memory" | "static";
}

const STATIC_SUGGESTIONS: MemorySuggestion[] = [
  { text: "Build an interactive dashboard for…", source: "static" },
  { text: "Design a landing page for…", source: "static" },
  { text: "Analyze this CSV with Python", source: "static" },
  { text: "Write an explainer with charts", source: "static" },
];

function truncate(s: string, max: number): string {
  return s.length > max ? s.slice(0, max - 1) + "…" : s;
}

/**
 * Fetch recent memory entries and derive contextual prompt suggestions.
 * Falls back to static suggestions when memory is empty or unavailable.
 */
export function useMemorySuggestions(): MemorySuggestion[] {
  const [suggestions, setSuggestions] = useState<MemorySuggestion[]>(STATIC_SUGGESTIONS);
  const sessions = useSessionStore((s) => s.sessions);
  const activeSessionId = useSessionStore((s) => s.activeSessionId);

  useEffect(() => {
    let cancelled = false;

    async function fetchSuggestions() {
      try {
        const activeSession = sessions.find((s) => s.id === activeSessionId);
        const projectId = activeSession?.projectId ?? "default";

        const { commands } = await import("../ipc/bindings");
        const result = await commands.memoryList(projectId);

        if (cancelled || result.status !== "ok") return;

        const entries = result.data;
        if (entries.length === 0) return;

        const recent = entries
          .sort((a, b) => b.transaction_time - a.transaction_time)
          .slice(0, 4);

        const memorySuggestions: MemorySuggestion[] = recent.map((entry) => ({
          text: `Continue working on: ${truncate(entry.summary || entry.content, 40)}`,
          source: "memory" as const,
        }));

        const filled = [
          ...memorySuggestions,
          ...STATIC_SUGGESTIONS.slice(memorySuggestions.length),
        ].slice(0, 4);

        if (!cancelled) setSuggestions(filled);
      } catch {
        // Memory unavailable — keep static suggestions
      }
    }

    void fetchSuggestions();
    return () => { cancelled = true; };
  }, [sessions, activeSessionId]);

  return suggestions;
}

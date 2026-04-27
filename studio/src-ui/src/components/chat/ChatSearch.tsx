import { useEffect, useRef } from "react";
import { Search, ChevronUp, ChevronDown, X } from "lucide-react";

interface ChatSearchProps {
  query: string;
  matchCount: number;
  currentIndex: number;
  onQueryChange: (q: string) => void;
  onNext: () => void;
  onPrev: () => void;
  onClose: () => void;
}

export function ChatSearch({
  query,
  matchCount,
  currentIndex,
  onQueryChange,
  onNext,
  onPrev,
  onClose,
}: ChatSearchProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  function handleKeyDown(e: React.KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "Enter" && e.shiftKey) {
      e.preventDefault();
      onPrev();
    } else if (e.key === "Enter") {
      e.preventDefault();
      onNext();
    }
  }

  return (
    <div
      className="flex items-center gap-2 px-3 py-2 border-b"
      style={{
        backgroundColor: "var(--bg-panel, var(--color-bg-panel, #1A1816))",
        borderColor: "var(--border-subtle, var(--color-border-subtle, #2A2724))",
      }}
    >
      <Search size={14} style={{ color: "var(--fg-tertiary, var(--color-fg-tertiary, #6E6963))" }} />
      <input
        ref={inputRef}
        type="text"
        value={query}
        onChange={(e) => onQueryChange(e.target.value)}
        onKeyDown={handleKeyDown}
        placeholder="Search in conversation..."
        className="flex-1 bg-transparent text-[13px] outline-none placeholder:opacity-50"
        style={{ color: "var(--fg-primary, var(--color-fg-primary, #F5F1EB))" }}
        aria-label="Search conversation"
      />
      {query && (
        <span
          className="text-[11px] tabular-nums shrink-0"
          style={{ color: "var(--fg-tertiary, var(--color-fg-tertiary, #6E6963))" }}
        >
          {matchCount === 0 ? "No results" : `${currentIndex + 1} of ${matchCount}`}
        </span>
      )}
      <button
        onClick={onPrev}
        disabled={matchCount === 0}
        className="p-0.5 rounded hover:bg-[var(--bg-raised,var(--color-bg-raised,#24211E))] disabled:opacity-30 transition-colors"
        aria-label="Previous match"
      >
        <ChevronUp size={14} style={{ color: "var(--fg-secondary, var(--color-fg-secondary, #A8A29A))" }} />
      </button>
      <button
        onClick={onNext}
        disabled={matchCount === 0}
        className="p-0.5 rounded hover:bg-[var(--bg-raised,var(--color-bg-raised,#24211E))] disabled:opacity-30 transition-colors"
        aria-label="Next match"
      >
        <ChevronDown size={14} style={{ color: "var(--fg-secondary, var(--color-fg-secondary, #A8A29A))" }} />
      </button>
      <button
        onClick={onClose}
        className="p-0.5 rounded hover:bg-[var(--bg-raised,var(--color-bg-raised,#24211E))] transition-colors"
        aria-label="Close search"
      >
        <X size={14} style={{ color: "var(--fg-secondary, var(--color-fg-secondary, #A8A29A))" }} />
      </button>
    </div>
  );
}

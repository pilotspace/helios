/**
 * VersionTab -- individual version tab in the version timeline.
 *
 * 28px height tab showing version label with selection state indicators:
 * - Active: 2px solid `--accent` bottom underline, `--fg-primary` text
 * - Compare selected: 2px dashed `--accent` underline
 * - Inactive: `--fg-tertiary` text, no underline
 *
 * Click: select version. Cmd+Click (metaKey): toggle compare.
 * Hover on unnamed autosave: shows "Name this version" ghost button.
 *
 * Accessibility: role="tab", aria-selected, aria-controls.
 *
 * @module
 */
import { useState, useCallback, useRef, type KeyboardEvent } from "react";
import { formatVersionLabel } from "../../hooks/use-version-history";
import type { VersionInfo } from "../../stores/artifact-store";

interface VersionTabProps {
  /** Version metadata. */
  version: VersionInfo;
  /** Whether this tab is the currently active/viewed version. */
  isActive: boolean;
  /** Whether this tab is selected for comparison (Cmd+click). */
  isCompare: boolean;
  /** Handler for regular click (select version). */
  onSelect: () => void;
  /** Handler for Cmd+click (toggle compare). */
  onCmdSelect: () => void;
  /** Handler for naming a version. */
  onNameVersion: (name: string) => void;
  /** ID for aria-controls (content panel). */
  panelId?: string;
}

/**
 * Individual version tab with selection state, compare indicator,
 * and inline rename for autosave promotion.
 */
export function VersionTab({
  version,
  isActive,
  isCompare,
  onSelect,
  onCmdSelect,
  onNameVersion,
  panelId,
}: VersionTabProps) {
  const [isHovered, setIsHovered] = useState(false);
  const [isNaming, setIsNaming] = useState(false);
  const [nameInput, setNameInput] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  const label = formatVersionLabel(version);
  const canName = version.name === null;

  // Handle click -- Cmd+click for compare, regular click for select
  const handleClick = useCallback(
    (e: React.MouseEvent) => {
      if (e.metaKey || e.ctrlKey) {
        onCmdSelect();
      } else {
        onSelect();
      }
    },
    [onSelect, onCmdSelect],
  );

  // Handle keyboard activation
  const handleKeyDown = useCallback(
    (e: KeyboardEvent<HTMLButtonElement>) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        if (e.metaKey || e.ctrlKey) {
          onCmdSelect();
        } else {
          onSelect();
        }
      }
    },
    [onSelect, onCmdSelect],
  );

  // Start inline naming
  const handleStartNaming = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      setIsNaming(true);
      setNameInput("");
      // Focus input after render
      requestAnimationFrame(() => {
        inputRef.current?.focus();
      });
    },
    [],
  );

  // Submit name on Enter or blur
  const handleNameSubmit = useCallback(() => {
    const trimmed = nameInput.trim();
    if (trimmed.length > 0) {
      onNameVersion(trimmed);
    }
    setIsNaming(false);
    setNameInput("");
  }, [nameInput, onNameVersion]);

  const handleNameKeyDown = useCallback(
    (e: KeyboardEvent<HTMLInputElement>) => {
      if (e.key === "Enter") {
        e.preventDefault();
        handleNameSubmit();
      } else if (e.key === "Escape") {
        e.preventDefault();
        setIsNaming(false);
        setNameInput("");
      }
    },
    [handleNameSubmit],
  );

  // Border style based on state
  const borderStyle = isActive
    ? "2px solid var(--color-accent, oklch(75% 0.18 250))"
    : isCompare
      ? "2px dashed var(--color-accent, oklch(75% 0.18 250))"
      : "2px solid transparent";

  const textColor = isActive
    ? "var(--color-fg-primary)"
    : "var(--color-fg-tertiary)";

  return (
    <div
      className="relative flex items-center"
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
    >
      <button
        type="button"
        role="tab"
        aria-selected={isActive}
        aria-controls={panelId}
        onClick={handleClick}
        onKeyDown={handleKeyDown}
        className="px-[var(--spacing-sm)] cursor-pointer select-none whitespace-nowrap transition-colors"
        style={{
          height: "28px",
          lineHeight: "28px",
          fontSize: "12px",
          fontWeight: 450,
          fontFamily: "var(--font-sans, 'Geist Sans', sans-serif)",
          color: textColor,
          borderBottom: borderStyle,
          background: "transparent",
          transitionDuration: "var(--duration-fast, 100ms)",
        }}
        data-testid={`version-tab-${version.version_number}`}
      >
        {label}
      </button>

      {/* "Name this version" ghost button -- hover on unnamed autosave tabs */}
      {isHovered && canName && !isNaming && (
        <button
          type="button"
          onClick={handleStartNaming}
          className="cursor-pointer select-none whitespace-nowrap hover:underline"
          style={{
            fontSize: "12px",
            fontWeight: 450,
            fontFamily: "var(--font-sans, 'Geist Sans', sans-serif)",
            color: "var(--color-fg-tertiary)",
            background: "transparent",
            border: "none",
            padding: "0 4px",
          }}
          data-testid={`name-version-${version.version_number}`}
        >
          Name this version
        </button>
      )}

      {/* Inline name input */}
      {isNaming && (
        <input
          ref={inputRef}
          type="text"
          value={nameInput}
          onChange={(e) => setNameInput(e.target.value.slice(0, 32))}
          onBlur={handleNameSubmit}
          onKeyDown={handleNameKeyDown}
          maxLength={32}
          placeholder="Version name"
          className="rounded-[var(--radius-sm)] border border-[var(--color-border-subtle)] px-[var(--spacing-xs)] outline-none"
          style={{
            height: "24px",
            fontSize: "12px",
            fontFamily: "var(--font-sans, 'Geist Sans', sans-serif)",
            color: "var(--color-fg-primary)",
            background: "var(--color-bg-deep)",
            width: "140px",
          }}
          data-testid={`name-input-${version.version_number}`}
        />
      )}
    </div>
  );
}

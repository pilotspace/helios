/**
 * MentionMenu -- two-level category -> item picker for @mentions.
 *
 * Triggered when the user types "@" anywhere in the composer.
 * Level 1: category list (Files, URLs, Past chats, Artifacts, Memory, MCP tools).
 * Level 2: item list for the selected category.
 *
 * The Artifacts category fetches session-scoped data from the backend via
 * `commands.artifactList(sessionId, null, null)`, plus cross-session results
 * via the `useArtifactSearch` hook (MEM-S07 v1: title-substring filter).
 * Other categories still use mock data (to be wired in their respective phases).
 *
 * Selecting an artifact inserts `@artifact:[title]` chip into the composer
 * (backspace-atomic). Cross-session search is debounced 150ms after last
 * keystroke per UI-SPEC Component 7.
 *
 * Keyboard behaviour:
 * - Arrow up/down: cmdk native navigation
 * - Enter: select category or item
 * - Esc: if in item list -> go back to categories; if in category list -> close menu
 * - Backspace on empty search in item list -> go back to categories
 *
 * @module
 */
import { useState, useCallback, useEffect, type KeyboardEvent, type RefObject } from "react";
import {
  Command,
  CommandInput,
  CommandList,
  CommandEmpty,
  CommandGroup,
  CommandItem,
} from "../ui/command";
import { Popover, PopoverContent, PopoverAnchor } from "../ui/popover";
import {
  File,
  Globe,
  MessageCircle,
  Box,
  Brain,
  Wrench,
  Bot,
  ChevronRight,
  ArrowLeft,
  FileCode,
  FileText,
  FileImage,
  FileJson,
  Table,
  Code,
} from "lucide-react";
import type { MentionChip } from "../../types/chat";
import type { ArtifactSummaryResponse, NamedAgentResponse } from "../../ipc/bindings";
import { useArtifactSearch, type ArtifactSearchResult } from "../../hooks/use-artifact-search";

interface MentionMenuProps {
  /** Whether the popover is open. */
  open: boolean;
  /** Close the menu (removes "@" from composer per UI-SPEC). */
  onClose: () => void;
  /** Called when the user selects a mention item. */
  onSelect: (chip: MentionChip) => void;
  /** Ref to the composer wrapper for popover anchoring. */
  anchorRef: RefObject<HTMLElement | null>;
  /** Optional: pre-select "artifacts" category (for @artifact: trigger). */
  initialCategory?: "artifacts" | null;
}

/** Category definitions -- icons are lucide-react components. */
const MENTION_CATEGORIES = [
  { id: "files" as const, label: "Files", Icon: File },
  { id: "urls" as const, label: "URLs", Icon: Globe },
  { id: "past-chats" as const, label: "Past chats", Icon: MessageCircle },
  { id: "artifacts" as const, label: "Artifacts", Icon: Box },
  { id: "memory" as const, label: "Memory", Icon: Brain },
  { id: "mcp-tools" as const, label: "MCP tools", Icon: Wrench },
  { id: "agents" as const, label: "Agents", Icon: Bot },
] as const;

type CategoryId = (typeof MENTION_CATEGORIES)[number]["id"];

/** Mock items for non-artifact, non-agent categories (real data in respective phases). */
const MOCK_ITEMS: Record<
  Exclude<CategoryId, "artifacts" | "agents">,
  Array<{ id: string; label: string; value: string; path?: string }>
> = {
  files: [
    { id: "f1", label: "main.rs", value: "src/main.rs", path: "src/main.rs" },
    { id: "f2", label: "Cargo.toml", value: "Cargo.toml", path: "Cargo.toml" },
    { id: "f3", label: "README.md", value: "README.md", path: "README.md" },
  ],
  urls: [
    { id: "u1", label: "docs.rs", value: "https://docs.rs", path: "https://docs.rs" },
  ],
  "past-chats": [
    { id: "c1", label: "Debug session #42", value: "session-42" },
  ],
  memory: [
    { id: "m1", label: "Project preferences", value: "mem-001" },
  ],
  "mcp-tools": [
    { id: "t1", label: "serena.find_symbol", value: "mcp__serena__find_symbol" },
  ],
};

/** Map artifact kind to a Lucide icon for display in the picker. */
const KIND_ICONS: Record<string, typeof FileCode> = {
  code: FileCode,
  markdown: FileText,
  html: Code,
  react: Code,
  jsx: Code,
  svg: FileImage,
  mermaid: FileImage,
  python: FileCode,
  json: FileJson,
  yaml: FileText,
  toml: FileText,
  csv: Table,
};

/** Get icon component for an artifact kind, with fallback. */
function getKindIcon(kind: string): typeof FileCode {
  return KIND_ICONS[kind.toLowerCase()] ?? Box;
}

/** Maximum number of artifact results shown in the picker. */
const MAX_ARTIFACT_RESULTS = 50;

/** Format a Unix ms timestamp as a relative date string for display. */
function formatRelativeDate(timestampMs: number): string {
  const now = Date.now();
  const diffMs = now - timestampMs;
  const diffMinutes = Math.floor(diffMs / 60_000);
  const diffHours = Math.floor(diffMs / 3_600_000);
  const diffDays = Math.floor(diffMs / 86_400_000);

  if (diffMinutes < 1) return "just now";
  if (diffMinutes < 60) return `${diffMinutes}m ago`;
  if (diffHours < 24) return `${diffHours}h ago`;
  if (diffDays < 7) return `${diffDays}d ago`;
  if (diffDays < 30) return `${Math.floor(diffDays / 7)}w ago`;
  return `${Math.floor(diffDays / 30)}mo ago`;
}

export function MentionMenu({
  open,
  onClose,
  onSelect,
  anchorRef,
  initialCategory,
}: MentionMenuProps) {
  const [selectedCategory, setSelectedCategory] = useState<CategoryId | null>(
    initialCategory ?? null,
  );
  const [artifactItems, setArtifactItems] = useState<ArtifactSummaryResponse[]>([]);
  const [artifactLoading, setArtifactLoading] = useState(false);
  const [artifactSearchQuery, setArtifactSearchQuery] = useState("");

  // Named agents — loaded from IPC when "Agents" category is selected.
  const [namedAgents, setNamedAgents] = useState<NamedAgentResponse[]>([]);
  const [agentsLoading, setAgentsLoading] = useState(false);

  // Cross-session artifact search (MEM-S07 v1: title-substring filter).
  // projectId is read lazily from session store to avoid a hook dependency
  // on the store (MentionMenu may mount before any session exists).
  const [projectId, setProjectId] = useState<string | null>(null);
  useEffect(() => {
    if (selectedCategory === "artifacts") {
      void (async () => {
        const { useSessionStore } = await import("../../stores/session-store");
        const state = useSessionStore.getState();
        const session = state.sessions.find((s) => s.id === state.activeSessionId);
        setProjectId(session?.projectId ?? null);
      })();
    }
  }, [selectedCategory]);

  const {
    results: crossSessionArtifacts,
    loading: crossSessionLoading,
    search: searchArtifacts,
  } = useArtifactSearch(projectId);

  // Reset category when menu closes
  const handleClose = useCallback(() => {
    setSelectedCategory(null);
    setArtifactItems([]);
    setNamedAgents([]);
    onClose();
  }, [onClose]);

  // When initialCategory changes (e.g., @artifact: trigger), update state
  useEffect(() => {
    if (open && initialCategory) {
      setSelectedCategory(initialCategory);
    }
  }, [open, initialCategory]);

  // Fetch artifacts when "Artifacts" category is selected
  useEffect(() => {
    if (selectedCategory !== "artifacts") return;

    let cancelled = false;
    setArtifactLoading(true);

    void (async () => {
      try {
        const { commands } = await import("../../ipc/bindings");
        const { useSessionStore } = await import("../../stores/session-store");
        const sessionId = useSessionStore.getState().activeSessionId;
        if (!sessionId || cancelled) {
          setArtifactLoading(false);
          return;
        }
        const result = await commands.artifactList(sessionId, null, null);
        if (cancelled) return;
        if (result.status === "ok") {
          setArtifactItems(result.data.slice(0, MAX_ARTIFACT_RESULTS));
        }
      } catch {
        // Fetch failed -- show empty state
      } finally {
        if (!cancelled) setArtifactLoading(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [selectedCategory]);

  // Fetch named agents from IPC when "Agents" category is selected.
  useEffect(() => {
    if (selectedCategory !== "agents") return;

    let cancelled = false;
    setAgentsLoading(true);

    void (async () => {
      try {
        const { commands } = await import("../../ipc/bindings");
        const result = await commands.agentList();
        if (cancelled) return;
        if (result.status === "ok") {
          setNamedAgents(result.data);
        }
      } catch {
        // IPC unavailable — show empty state
      } finally {
        if (!cancelled) setAgentsLoading(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [selectedCategory]);

  const handleKeyDown = useCallback(
    (e: KeyboardEvent<HTMLDivElement>) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (selectedCategory !== null) {
          // Go back to category list
          setSelectedCategory(null);
          setArtifactItems([]);
          setNamedAgents([]);
        } else {
          handleClose();
        }
        return;
      }
      // Backspace on empty search in item list -> go back to categories
      if (e.key === "Backspace" && selectedCategory !== null) {
        const input = e.currentTarget.querySelector<HTMLInputElement>("[cmdk-input]");
        if (input && input.value === "") {
          e.preventDefault();
          setSelectedCategory(null);
          setArtifactItems([]);
          setNamedAgents([]);
        }
      }
    },
    [selectedCategory, handleClose],
  );

  const handleMockItemSelect = useCallback(
    (item: { id: string; label: string; value: string; path?: string }) => {
      // Guard: this handler is only reachable for non-artifact, non-agent categories.
      // The "artifacts" and "agents" branches have dedicated handlers above.
      if (!selectedCategory || selectedCategory === "artifacts" || selectedCategory === "agents") return;
      const chip: MentionChip = {
        id: crypto.randomUUID(),
        category: selectedCategory as Exclude<MentionChip["category"], "element">,
        label: item.label,
        value: item.value,
        path: item.path,
      };
      onSelect(chip);
      setSelectedCategory(null);
    },
    [selectedCategory, onSelect],
  );

  const handleArtifactSelect = useCallback(
    (artifact: ArtifactSummaryResponse) => {
      const chip: MentionChip = {
        id: crypto.randomUUID(),
        category: "artifacts",
        label: `@artifact:${artifact.title}`,
        value: artifact.artifact_id,
        artifactId: artifact.artifact_id,
        kind: artifact.kind,
      };
      onSelect(chip);
      setSelectedCategory(null);
      setArtifactItems([]);
      setArtifactSearchQuery("");
    },
    [onSelect],
  );

  /** Handle cross-session artifact selection (Past Artifacts group). */
  const handleCrossSessionArtifactSelect = useCallback(
    (result: ArtifactSearchResult) => {
      const chip: MentionChip = {
        id: crypto.randomUUID(),
        category: "artifacts",
        label: `@artifact:${result.title}`,
        value: result.id,
        artifactId: result.id,
        kind: result.kind,
      };
      onSelect(chip);
      setSelectedCategory(null);
      setArtifactItems([]);
      setArtifactSearchQuery("");
    },
    [onSelect],
  );

  /** Handle named agent selection — inserts @agent:<name> chip. */
  const handleNamedAgentSelect = useCallback(
    (agent: NamedAgentResponse) => {
      const chip: MentionChip = {
        id: crypto.randomUUID(),
        category: "element",
        label: `@${agent.name}`,
        value: agent.name,
      };
      onSelect(chip);
      setSelectedCategory(null);
      setNamedAgents([]);
    },
    [onSelect],
  );

  const categoryMeta = selectedCategory
    ? MENTION_CATEGORIES.find((c) => c.id === selectedCategory)
    : null;

  return (
    <Popover open={open}>
      <PopoverAnchor ref={anchorRef as RefObject<HTMLDivElement>} />
      <PopoverContent
        side="top"
        align="start"
        sideOffset={8}
        onOpenAutoFocus={(e) => e.preventDefault()}
        onInteractOutside={handleClose}
        className="w-[420px] max-h-[280px] p-0 shadow-[0_8px_32px_rgba(0,0,0,0.4)]"
        style={{
          background: "var(--color-bg-raised)",
          border: "1px solid var(--color-border-subtle)",
          borderRadius: "var(--radius-md)",
        }}
      >
        <Command
          className="bg-transparent"
          loop
          aria-label="Mention"
          onKeyDown={handleKeyDown}
        >
          {selectedCategory !== null && categoryMeta ? (
            // ----------------------------------------------------------------
            // Level 2: item list for the selected category
            // ----------------------------------------------------------------
            <>
              {/* Back header */}
              <button
                type="button"
                onClick={() => {
                  setSelectedCategory(null);
                  setArtifactItems([]);
                  setNamedAgents([]);
                }}
                className="flex items-center gap-[var(--spacing-xs)] w-full px-[var(--spacing-sm)] h-[36px] text-[13px] font-[450] hover:bg-[var(--color-bg-panel)] transition-colors"
                style={{
                  color: "var(--color-fg-primary)",
                  borderBottom: "1px solid var(--color-border-subtle)",
                  transitionDuration: "var(--duration-instant)",
                }}
              >
                <ArrowLeft className="w-[14px] h-[14px]" style={{ color: "var(--color-fg-secondary)" }} />
                <categoryMeta.Icon className="w-[14px] h-[14px]" style={{ color: "var(--color-fg-secondary)" }} />
                <span>{categoryMeta.label}</span>
              </button>
              <CommandInput
                placeholder={selectedCategory === "artifacts" ? "Search all artifacts..." : `Search ${categoryMeta.label.toLowerCase()}...`}
                autoFocus
                className="h-[36px] text-[13px]"
                style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
                onValueChange={(value) => {
                  if (selectedCategory === "artifacts") {
                    setArtifactSearchQuery(value);
                    searchArtifacts(value);
                  }
                }}
              />
              <CommandList className="max-h-[200px] overflow-y-auto">
                {selectedCategory === "artifacts" ? (
                  // Artifacts -- session-scoped + cross-session search
                  <>
                    <CommandEmpty
                      className="py-[var(--spacing-md)] text-center text-[13px]"
                      style={{ color: "var(--color-fg-tertiary)" }}
                    >
                      {artifactLoading || crossSessionLoading
                        ? "Loading artifacts..."
                        : "No matching artifacts. Start a new conversation to create one."}
                    </CommandEmpty>
                    {/* Session-scoped artifacts (current session) */}
                    {artifactItems.length > 0 && (
                      <CommandGroup heading="Current Session">
                        {artifactItems.map((artifact) => {
                          const KindIcon = getKindIcon(artifact.kind);
                          return (
                            <CommandItem
                              key={artifact.artifact_id}
                              value={artifact.title}
                              onSelect={() => handleArtifactSelect(artifact)}
                              className="h-[40px] px-[8px] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450]"
                              style={{ color: "var(--color-fg-primary)" }}
                            >
                              <KindIcon
                                className="w-[16px] h-[16px] flex-shrink-0"
                                style={{ color: "var(--color-fg-secondary)" }}
                              />
                              <span className="font-[450] truncate max-w-[220px]">{artifact.title}</span>
                              <span
                                className="ml-auto text-[11px] px-[4px] py-[1px] rounded-[var(--radius-sm)] bg-[var(--color-bg-deep)] border border-[var(--color-border-subtle)]"
                                style={{ color: "var(--color-fg-tertiary)" }}
                              >
                                {artifact.kind}
                              </span>
                            </CommandItem>
                          );
                        })}
                      </CommandGroup>
                    )}
                    {/* Cross-session artifacts (Past Artifacts -- MEM-S07 v1) */}
                    {artifactSearchQuery.trim() && crossSessionArtifacts.length > 0 && (
                      <CommandGroup heading="Past Artifacts">
                        {crossSessionArtifacts
                          .filter((r) => !artifactItems.some((a) => a.artifact_id === r.id))
                          .map((result) => {
                            const KindIcon = getKindIcon(result.kind);
                            return (
                              <CommandItem
                                key={`cross-${result.id}`}
                                value={`${result.title} past`}
                                onSelect={() => handleCrossSessionArtifactSelect(result)}
                                className="h-[40px] px-[8px] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450]"
                                style={{ color: "var(--color-fg-primary)" }}
                              >
                                <KindIcon
                                  className="w-[16px] h-[16px] flex-shrink-0"
                                  style={{ color: "var(--color-fg-secondary)" }}
                                />
                                <span className="font-[450] truncate max-w-[220px]">{result.title}</span>
                                <span
                                  className="ml-auto text-[11px] font-[400]"
                                  style={{ color: "var(--color-fg-secondary)" }}
                                >
                                  Last used {formatRelativeDate(result.lastUsed)}
                                </span>
                              </CommandItem>
                            );
                          })}
                      </CommandGroup>
                    )}
                  </>
                ) : selectedCategory === "agents" ? (
                  // Agents -- loaded from IPC (Phase 16: helios-extensibility)
                  <>
                    <CommandEmpty
                      className="py-[var(--spacing-md)] text-center text-[13px]"
                      style={{ color: "var(--color-fg-tertiary)" }}
                    >
                      {agentsLoading
                        ? "Loading agents..."
                        : "No named agents found. Add agents to .helios/agents/."}
                    </CommandEmpty>
                    {namedAgents.length > 0 && (
                      <CommandGroup
                        heading="Agents"
                        data-testid="mention-menu-agents-group"
                      >
                        {namedAgents.map((agent) => (
                          <CommandItem
                            key={agent.name}
                            value={`${agent.name} ${agent.description}`}
                            onSelect={() => handleNamedAgentSelect(agent)}
                            className="h-[40px] px-[8px] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450]"
                            style={{ color: "var(--color-fg-primary)" }}
                            data-testid="mention-menu-agent-item"
                          >
                            <Bot
                              className="w-[14px] h-[14px] flex-shrink-0"
                              style={{ color: "var(--color-fg-secondary)" }}
                            />
                            <span className="font-[450] truncate max-w-[160px]">
                              @{agent.name}
                            </span>
                            <span
                              className="ml-auto text-[11px] truncate max-w-[160px]"
                              style={{ color: "var(--color-fg-secondary)" }}
                            >
                              {agent.description}
                            </span>
                          </CommandItem>
                        ))}
                      </CommandGroup>
                    )}
                  </>
                ) : (
                  // Other categories -- mock data
                  <>
                    <CommandEmpty
                      className="py-[var(--spacing-md)] text-center text-[13px]"
                      style={{ color: "var(--color-fg-tertiary)" }}
                    >
                      No items found.
                    </CommandEmpty>
                    <CommandGroup>
                      {MOCK_ITEMS[selectedCategory as Exclude<CategoryId, "artifacts" | "agents">].map((item) => (
                        <CommandItem
                          key={item.id}
                          value={`${item.label} ${item.path ?? ""}`}
                          onSelect={() => handleMockItemSelect(item)}
                          className="h-[32px] px-[var(--spacing-sm)] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450]"
                          style={{ color: "var(--color-fg-primary)" }}
                        >
                          <categoryMeta.Icon
                            className="w-[14px] h-[14px] flex-shrink-0"
                            style={{ color: "var(--color-fg-secondary)" }}
                          />
                          <span className="font-[450]">{item.label}</span>
                          {item.path && (
                            <span
                              className="ml-auto text-[11px] truncate max-w-[160px]"
                              style={{ color: "var(--color-fg-secondary)" }}
                            >
                              {item.path}
                            </span>
                          )}
                        </CommandItem>
                      ))}
                    </CommandGroup>
                  </>
                )}
              </CommandList>
            </>
          ) : (
            // ----------------------------------------------------------------
            // Level 1: category list
            // ----------------------------------------------------------------
            <>
              <CommandInput
                placeholder="Search categories..."
                autoFocus
                className="h-[36px] text-[13px]"
                style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
              />
              <CommandList className="max-h-[240px] overflow-y-auto">
                <CommandEmpty
                  className="py-[var(--spacing-md)] text-center text-[13px]"
                  style={{ color: "var(--color-fg-tertiary)" }}
                >
                  No categories found.
                </CommandEmpty>
                <CommandGroup>
                  {MENTION_CATEGORIES.map(({ id, label, Icon }) => (
                    <CommandItem
                      key={id}
                      value={label}
                      onSelect={() => setSelectedCategory(id)}
                      className="h-[32px] px-[var(--spacing-sm)] flex items-center gap-[var(--spacing-sm)] text-[13px] font-[450]"
                      style={{ color: "var(--color-fg-primary)" }}
                    >
                      <Icon
                        className="w-[16px] h-[16px] flex-shrink-0"
                        style={{ color: "var(--color-fg-secondary)" }}
                      />
                      <span className="font-[450]">{label}</span>
                      <ChevronRight
                        className="w-[14px] h-[14px] ml-auto"
                        style={{ color: "var(--color-fg-tertiary)" }}
                      />
                    </CommandItem>
                  ))}
                </CommandGroup>
              </CommandList>
            </>
          )}
        </Command>
      </PopoverContent>
    </Popover>
  );
}

/**
 * TDD tests for CommandPalette and ShortcutOverlay components.
 *
 * Plan 12-06, Task 1 tests:
 * - Test 1: command_palette_renders_five_groups
 * - Test 2: command_palette_search_filters_items
 * - Test 3: command_palette_escape_closes_dialog
 * - Test 4: command_palette_item_select_calls_handler
 * - Test 5: shortcut_overlay_renders_all_five_groups
 * - Test 6: shortcut_overlay_shows_15_shortcuts
 *
 * RED gate: fails until components exist and export correctly.
 * GREEN gate: passes once implementation is complete.
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";

// ---------------------------------------------------------------------------
// jsdom polyfills — cmdk uses ResizeObserver + scrollIntoView internally
// ---------------------------------------------------------------------------
if (typeof globalThis.ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class ResizeObserver {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}

// cmdk calls scrollIntoView on selected items; jsdom doesn't implement it
if (typeof Element.prototype.scrollIntoView === "undefined") {
  Element.prototype.scrollIntoView = () => {};
}

// ---------------------------------------------------------------------------
// Mocks — prevent IPC/Tauri runtime errors in jsdom
// ---------------------------------------------------------------------------

// Mock Tauri core
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn() }));

// Hoisted mocks for IPC bindings
const { mockCreateSession } = vi.hoisted(() => ({
  mockCreateSession: vi.fn().mockResolvedValue({
    status: "ok",
    data: {
      id: "sess-1",
      title: "Test Session",
      pinned: false,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
      project_id: null,
      parent_session_id: null,
    },
  }),
}));

vi.mock("../../ipc/bindings", () => ({
  commands: {
    createSession: mockCreateSession,
  },
}));

// Mock plugin-shell for the "Documentation" external link (T-12-14 mitigation)
vi.mock("@tauri-apps/plugin-shell", () => ({
  open: vi.fn().mockResolvedValue(undefined),
}));

// Mock session store for Recent Chats group.
// useSessionStore is called as a selector: useSessionStore((s) => s.sessions)
// fakeSessionStore must be hoisted so it is available inside the vi.mock factory
// (vi.mock calls are hoisted above module body by Vitest at compile time).
const { fakeSessionStore } = vi.hoisted(() => ({
  fakeSessionStore: {
    sessions: [
      {
        id: "s1",
        title: "Recent Chat 1",
        pinned: false,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
        projectId: null,
        parentSessionId: null,
      },
    ] as Array<{
      id: string;
      title: string;
      pinned: boolean;
      createdAt: string;
      updatedAt: string;
      projectId: null;
      parentSessionId: null;
    }>,
    addSession: vi.fn(),
    getState: () => ({ addSession: vi.fn() }),
  },
}));

vi.mock("../../stores/session-store", () => ({
  useSessionStore: vi.fn(
    <T,>(selector: (s: typeof fakeSessionStore) => T) =>
      selector(fakeSessionStore),
  ),
}));

// ---------------------------------------------------------------------------
// Lazy import after mocks
// ---------------------------------------------------------------------------
const { CommandPalette } = await import(
  "../../components/palette/CommandPalette"
);
const { ShortcutOverlay } = await import(
  "../../components/palette/ShortcutOverlay"
);

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
beforeEach(() => {
  vi.clearAllMocks();
});

// ---------------------------------------------------------------------------
// Test 1: CommandPalette renders 5 group headings
// ---------------------------------------------------------------------------
describe("command_palette_renders_five_groups", () => {
  it("renders Navigate, Actions, Recent Chats, Settings, Help when open", () => {
    render(
      <CommandPalette
        open={true}
        onOpenChange={vi.fn()}
        onOpenSettings={vi.fn()}
        onOpenShortcuts={vi.fn()}
      />,
    );
    expect(screen.getByText("Navigate")).toBeInTheDocument();
    expect(screen.getByText("Actions")).toBeInTheDocument();
    expect(screen.getByText("Recent Chats")).toBeInTheDocument();
    expect(screen.getByText("Settings")).toBeInTheDocument();
    expect(screen.getByText("Help")).toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// Test 2: Typing "appear" filters to matching items
// ---------------------------------------------------------------------------
describe("command_palette_search_filters_items", () => {
  it("typing 'appear' shows Appearance item in Settings group", () => {
    render(
      <CommandPalette
        open={true}
        onOpenChange={vi.fn()}
        onOpenSettings={vi.fn()}
        onOpenShortcuts={vi.fn()}
      />,
    );
    const input = screen.getByPlaceholderText(
      "Search commands, settings, and chats...",
    );
    fireEvent.change(input, { target: { value: "appear" } });
    expect(screen.getByText("Appearance")).toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// Test 3: Escape closes the dialog
// ---------------------------------------------------------------------------
describe("command_palette_escape_closes_dialog", () => {
  it("pressing Escape calls onOpenChange(false)", () => {
    const onOpenChange = vi.fn();
    render(
      <CommandPalette
        open={true}
        onOpenChange={onOpenChange}
        onOpenSettings={vi.fn()}
        onOpenShortcuts={vi.fn()}
      />,
    );
    // cmdk CommandDialog handles Escape internally by calling onOpenChange(false)
    // via the Radix Dialog primitive
    const dialog = screen.getByRole("dialog");
    fireEvent.keyDown(dialog, { key: "Escape", code: "Escape" });
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});

// ---------------------------------------------------------------------------
// Test 4: Clicking "New Chat" calls createSession via session store
// ---------------------------------------------------------------------------
describe("command_palette_item_select_calls_handler", () => {
  it("clicking New Chat item invokes createSession IPC command", async () => {
    render(
      <CommandPalette
        open={true}
        onOpenChange={vi.fn()}
        onOpenSettings={vi.fn()}
        onOpenShortcuts={vi.fn()}
      />,
    );
    const newChatItem = screen.getByText("New Chat");
    fireEvent.click(newChatItem);
    // Allow async IPC to resolve
    await vi.waitFor(() => {
      expect(mockCreateSession).toHaveBeenCalled();
    });
  });
});

// ---------------------------------------------------------------------------
// Test 5: ShortcutOverlay renders all 5 group headings
// ---------------------------------------------------------------------------
describe("shortcut_overlay_renders_all_five_groups", () => {
  it("renders General, Chat, Artifacts, Agent, Navigation when open", () => {
    render(<ShortcutOverlay open={true} onOpenChange={vi.fn()} />);
    expect(screen.getByText("General")).toBeInTheDocument();
    expect(screen.getByText("Chat")).toBeInTheDocument();
    expect(screen.getByText("Artifacts")).toBeInTheDocument();
    expect(screen.getByText("Agent")).toBeInTheDocument();
    expect(screen.getByText("Navigation")).toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// Test 6: ShortcutOverlay shows at least 15 shortcuts
// ---------------------------------------------------------------------------
describe("shortcut_overlay_shows_15_shortcuts", () => {
  it("renders 15 or more kbd elements for the shortcut table", () => {
    render(<ShortcutOverlay open={true} onOpenChange={vi.fn()} />);
    // Each shortcut row contains one or more <kbd> elements
    const kbdElements = document.querySelectorAll("kbd");
    expect(kbdElements.length).toBeGreaterThanOrEqual(15);
  });
});

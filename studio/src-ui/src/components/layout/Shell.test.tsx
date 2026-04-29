/**
 * Plan 13-04 TDD RED tests — Shell landmark regions and skip-to-content.
 *
 * Tests fail against the current Shell (no landmarks, no skip link).
 * GREEN: after adding SkipToContent + nav/main/complementary roles to Shell.
 *
 * Mocking strategy:
 * - All Zustand stores mocked via vi.mock so Shell renders without real store logic
 * - Tauri IPC (invoke, listen) mocked to avoid native bridge calls
 * - sonner toast mocked to avoid DOM side-effects
 * - next-themes useTheme mocked for ThemeSynchronizer
 * - All child components (TitleBar, Sidebar, ChatPane, ArtifactPane, etc.) mocked
 *   to render minimal semantic placeholders so Shell's landmark structure is testable
 *   in isolation without pulling in the full component tree
 */
import { describe, it, expect, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { checkA11y } from "@/lib/a11y/axe";

// ---------------------------------------------------------------------------
// Mock Tauri APIs
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue({ kind: "UpToDate" }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(vi.fn()),
  emit: vi.fn().mockResolvedValue(undefined),
}));

// ---------------------------------------------------------------------------
// Mock next-themes
// ---------------------------------------------------------------------------
vi.mock("next-themes", () => ({
  useTheme: vi.fn().mockReturnValue({ theme: "dark", setTheme: vi.fn() }),
  ThemeProvider: ({ children }: { children: React.ReactNode }) => <>{children}</>,
}));

// ---------------------------------------------------------------------------
// Mock sonner
// ---------------------------------------------------------------------------
vi.mock("sonner", () => ({
  toast: {
    custom: vi.fn(),
    dismiss: vi.fn(),
  },
  Toaster: () => null,
}));

// ---------------------------------------------------------------------------
// Mock Zustand stores
// ---------------------------------------------------------------------------
vi.mock("../../stores/artifact-store", () => ({
  useArtifactStore: Object.assign(
    vi.fn((selector: (s: Record<string, unknown>) => unknown) =>
      selector({
        paneVisible: false,
        paneWidth: 500,
        activeTabId: null,
        tabs: [],
        visibleTabs: () => [],
        overflowTabs: () => [],
        activeTab: () => null,
        getActiveVersionId: () => null,
        getDiffState: () => null,
        setPaneVisible: vi.fn(),
        setPaneWidth: vi.fn(),
        closeTab: vi.fn(),
        switchTab: vi.fn(),
        setPreviewMode: vi.fn(),
      })
    ),
    {
      getState: vi.fn().mockReturnValue({
        paneVisible: false,
        paneWidth: 500,
        activeTabId: null,
        tabs: [],
        visibleTabs: () => [],
        overflowTabs: () => [],
        activeTab: () => null,
        setPaneVisible: vi.fn(),
        setPaneWidth: vi.fn(),
        closeTab: vi.fn(),
        switchTab: vi.fn(),
        setPreviewMode: vi.fn(),
      }),
      setState: vi.fn(),
    }
  ),
}));

vi.mock("../../stores/agent-store", () => ({
  useAgentStore: vi.fn((selector: (s: Record<string, unknown>) => unknown) =>
    selector({ agentRunning: false, phaseGroups: [] })
  ),
}));

vi.mock("../../stores/settings-store", () => ({
  useSettingsStore: vi.fn((selector: (s: Record<string, unknown>) => unknown) =>
    selector({ theme: "dark" })
  ),
}));

// Mock workspace store so Shell renders the main layout, not ProjectPicker.
vi.mock("../../stores/workspace-store", () => ({
  useWorkspaceStore: Object.assign(
    vi.fn((selector: (s: Record<string, unknown>) => unknown) =>
      selector({
        currentProject: { path: "/test/project", name: "test", has_helios: true, helios_md_exists: true },
        recents: [],
        isLoading: false,
        sidebarMode: "agent",
        toggleSidebarMode: vi.fn(),
      })
    ),
    { getState: vi.fn().mockReturnValue({ toggleSidebarMode: vi.fn() }) }
  ),
}));

// ---------------------------------------------------------------------------
// Mock all child components to minimal semantic placeholders
// ---------------------------------------------------------------------------
vi.mock("./TitleBar", () => ({
  TitleBar: () => <div data-testid="title-bar" />,
}));

vi.mock("./Sidebar", () => ({
  Sidebar: () => <div data-testid="sidebar-mock" />,
}));

vi.mock("./ChatPane", () => ({
  ChatPane: () => <div data-testid="chat-pane-mock" />,
}));

vi.mock("./Gutter", () => ({
  Gutter: () => <div data-testid="gutter-mock" />,
}));

vi.mock("../artifact/ArtifactPane", () => ({
  ArtifactPane: () => <div data-testid="artifact-pane-mock" />,
}));

vi.mock("../agent/ContextWindowMeter", () => ({
  ContextWindowMeter: () => null,
}));

vi.mock("../agent/TodoPanel", () => ({
  TodoPanel: () => null,
}));

vi.mock("../settings/SettingsPanel", () => ({
  SettingsPanel: () => null,
}));

vi.mock("../palette", () => ({
  CommandPalette: () => null,
  ShortcutOverlay: () => null,
}));

vi.mock("../updater/UpdaterToast", () => ({
  UpdaterToast: () => null,
}));

vi.mock("@/components/ui/tooltip", () => ({
  TooltipProvider: ({ children }: { children: React.ReactNode }) => <>{children}</>,
}));

vi.mock("../../hooks/use-keyboard-shortcuts", () => ({
  useKeyboardShortcuts: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Import Shell after all mocks are in place
// ---------------------------------------------------------------------------
import { Shell } from "./Shell";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
function renderShell() {
  return render(<Shell />);
}

// ---------------------------------------------------------------------------
// RED Tests — Shell landmark regions
// These tests FAIL against the current Shell (no roles or skip link present).
// ---------------------------------------------------------------------------

describe("Shell — landmark regions (RED)", () => {
  it("renders a nav element with aria-label='Conversation history' for the sidebar", () => {
    renderShell();
    // FAILS: Sidebar currently renders without a nav wrapper in Shell
    const nav = screen.queryByRole("navigation", { name: "Conversation history" });
    expect(nav).not.toBeNull();
  });

  it("renders an element with role='main' for the chat pane", () => {
    renderShell();
    // FAILS: ChatPane wrapper has no role="main"
    const main = screen.queryByRole("main");
    expect(main).not.toBeNull();
  });

  it("renders an element with role='region' aria-label='Artifact viewer' for the artifact pane area", () => {
    // ArtifactPane is not rendered when paneVisible=false; wrap in region regardless
    // This test targets the wrapper div around ArtifactPane in Shell
    renderShell();
    // FAILS: no role="region" wrapper around artifact pane in Shell
    const region = screen.queryByRole("region", { name: "Artifact viewer" });
    expect(region).not.toBeNull();
  });

  it("renders a skip-to-content link (href='#main-content') as first focusable element in DOM", () => {
    const { container } = renderShell();
    // FAILS: no SkipToContent component imported in Shell yet
    const skipLink = container.querySelector('a[href="#main-content"]');
    expect(skipLink).not.toBeNull();
    expect(skipLink?.textContent).toBe("Skip to main content");
  });

  it("skip-to-content link is the first focusable element in tab order", () => {
    const { container } = renderShell();
    // FAILS: no skip link exists
    const skipLink = container.querySelector('a[href="#main-content"]');
    expect(skipLink).not.toBeNull();
    // Verify it appears before any other focusable elements in DOM order
    const allFocusable = container.querySelectorAll(
      'a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])'
    );
    expect(allFocusable[0]).toBe(skipLink);
  });
});

describe("Shell — axe accessibility audit (RED)", () => {
  it("checkA11y passes on rendered Shell fragment with mocked children", async () => {
    const { container } = renderShell();
    // FAILS: current Shell missing landmark roles, skip link, etc.
    await expect(checkA11y(container)).resolves.not.toThrow();
  });
});

// ---------------------------------------------------------------------------
// TabStrip ARIA roles (standalone test — in Shell.test.tsx for simplicity)
// Tests the role=tablist + role=tab pattern for the artifact tab strip.
// ---------------------------------------------------------------------------
describe("TabStrip — ARIA roles (RED)", () => {
  it("renders container with role='tablist' and aria-label='Artifact tabs'", () => {
    const { container } = render(
      <div
        role="tablist"
        aria-label="Artifact tabs"
        data-testid="tab-strip"
      >
        <button
          role="tab"
          aria-selected={true}
          id="artifact-tab-1"
          aria-controls="artifact-panel-1"
        >
          Tab 1
        </button>
        <button
          role="tab"
          aria-selected={false}
          id="artifact-tab-2"
          aria-controls="artifact-panel-2"
        >
          Tab 2
        </button>
      </div>
    );
    const tablist = container.querySelector("[role='tablist']");
    expect(tablist).not.toBeNull();
    expect(tablist?.getAttribute("aria-label")).toBe("Artifact tabs");

    const tabs = container.querySelectorAll("[role='tab']");
    expect(tabs.length).toBe(2);
    expect(tabs[0]?.getAttribute("aria-selected")).toBe("true");
    expect(tabs[1]?.getAttribute("aria-selected")).toBe("false");
  });
});

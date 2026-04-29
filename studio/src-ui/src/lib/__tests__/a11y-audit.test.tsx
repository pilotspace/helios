/**
 * Accessibility audit tests — WCAG 2.1 AA cross-cutting invariants.
 *
 * These tests verify accessibility invariants that span multiple components
 * or that are not adequately covered by per-component unit tests.
 *
 * Per-component tests already covering some of these concerns:
 *   - Shell landmark regions + skip-to-content: src/components/layout/Shell.test.tsx
 *   - StateIndicator ARIA + axe: src/components/ui/state-indicator.test.tsx (when GREEN)
 *   - useReducedMotion: src/hooks/use-reduced-motion.test.ts
 *
 * This suite focuses on the gaps:
 *   A1  — SkipToContent component renders correct href and text in isolation
 *   A2  — SkipToContent skip link passes axe audit
 *   A3  — SkipToContent is the first focusable element in DOM order
 *   A4  — SettingsPanel dialog has accessible name (aria-label) and sr-only title
 *   A5  — SettingsPanel open dialog passes axe audit
 *   A6  — Markdown renderer output passes axe audit for standard content
 *   A7  — Markdown renderer GFM table passes axe audit
 *   A8  — HtmlRenderer code view passes axe audit
 *   A9  — Icon-only button without aria-label fails axe audit (negative test)
 *   A10 — useReducedMotion returns true when matchMedia reports reduced motion
 *   A11 — useReducedMotion returns false when matchMedia reports no preference
 *   A12 — Shell renders exactly one main landmark (no duplicate main)
 *   A13 — Shell renders navigation landmark with aria-label='Conversation history'
 */

import React from "react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen } from "@testing-library/react";
import { renderHook } from "@testing-library/react";
import { checkA11y } from "../a11y/axe";

// ---------------------------------------------------------------------------
// Top-level mocks (hoisted before any module evaluation by Vitest)
// ---------------------------------------------------------------------------

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue({ kind: "UpToDate" }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(vi.fn()),
  emit: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("next-themes", () => ({
  useTheme: vi.fn().mockReturnValue({ theme: "dark", setTheme: vi.fn() }),
  ThemeProvider: ({ children }: { children: React.ReactNode }) => <>{children}</>,
}));
vi.mock("sonner", () => ({
  toast: { custom: vi.fn(), dismiss: vi.fn() },
  Toaster: () => null,
}));

// Shell child mocks
vi.mock("../../components/layout/TitleBar", () => ({
  TitleBar: () => <div data-testid="title-bar" />,
}));
vi.mock("../../components/layout/Sidebar", () => ({
  Sidebar: () => <div data-testid="sidebar-mock" />,
}));
vi.mock("../../components/layout/ChatPane", () => ({
  ChatPane: () => <div data-testid="chat-pane-mock" />,
}));
vi.mock("../../components/layout/Gutter", () => ({
  Gutter: () => <div data-testid="gutter-mock" />,
}));
vi.mock("../../components/artifact/ArtifactPane", () => ({
  ArtifactPane: () => <div data-testid="artifact-pane-mock" />,
}));
vi.mock("../../components/agent/ContextWindowMeter", () => ({
  ContextWindowMeter: () => null,
}));
vi.mock("../../components/agent/TodoPanel", () => ({
  TodoPanel: () => null,
}));
// SettingsPanel is mocked for Shell (A12/A13), but A4/A5 import the REAL one.
// vi.importActual is used in those tests to bypass this mock.
vi.mock("../../components/settings/SettingsPanel", () => ({
  SettingsPanel: () => null,
}));
vi.mock("../../components/palette", () => ({
  CommandPalette: () => null,
  ShortcutOverlay: () => null,
}));
vi.mock("../../components/updater/UpdaterToast", () => ({
  UpdaterToast: () => null,
}));
vi.mock("@/components/ui/tooltip", () => ({
  TooltipProvider: ({ children }: { children: React.ReactNode }) => <>{children}</>,
}));
vi.mock("../../hooks/use-keyboard-shortcuts", () => ({
  useKeyboardShortcuts: vi.fn(),
}));

// Store mocks for Shell
vi.mock("../../stores/artifact-store", () => ({
  useArtifactStore: Object.assign(
    vi.fn((s: (x: object) => unknown) =>
      s({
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
      }),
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
    },
  ),
}));
vi.mock("../../stores/agent-store", () => ({
  useAgentStore: vi.fn((s: (x: object) => unknown) =>
    s({ agentRunning: false, phaseGroups: [] }),
  ),
}));
vi.mock("../../stores/settings-store", () => ({
  useSettingsStore: vi.fn((s: (x: object) => unknown) =>
    s({ theme: "dark" }),
  ),
}));
vi.mock("../../stores/model-store", () => ({
  useModelStore: vi.fn((s: (x: object) => unknown) =>
    s({ providers: [] }),
  ),
}));
vi.mock("../../stores/workspace-store", () => ({
  useWorkspaceStore: Object.assign(
    vi.fn((s: (x: object) => unknown) =>
      s({
        currentProject: { path: "/test/project", name: "test", has_helios: true, helios_md_exists: true },
        recents: [],
        isLoading: false,
        sidebarMode: "agent",
        toggleSidebarMode: vi.fn(),
      }),
    ),
    { getState: vi.fn().mockReturnValue({ toggleSidebarMode: vi.fn() }) },
  ),
}));
vi.mock("../../components/project/ProjectPicker", () => ({
  ProjectPicker: () => <div data-testid="project-picker-mock" />,
}));

// SettingsPanel's heavy child panels
vi.mock("../../components/settings/ModelProviders", () => ({
  ModelProviders: () => <div>ModelProviders stub</div>,
}));
vi.mock("../../components/settings/SpendCapPanel", () => ({
  SpendCapPanel: () => <div>SpendCapPanel stub</div>,
}));
vi.mock("../../components/settings/MemorySettingsPanel", () => ({
  MemorySettingsPanel: () => <div>MemorySettingsPanel stub</div>,
}));
vi.mock("../../components/settings/GlobalMemoryToggle", () => ({
  GlobalMemoryToggle: () => <div>GlobalMemoryToggle stub</div>,
}));

// ---------------------------------------------------------------------------
// matchMedia mock factory — used for useReducedMotion tests
// ---------------------------------------------------------------------------
function makeMqlMock(matches: boolean) {
  return {
    matches,
    media: "(prefers-reduced-motion: reduce)",
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  };
}

beforeEach(() => {
  vi.stubGlobal("matchMedia", vi.fn(() => makeMqlMock(false)));
});

afterEach(() => {
  vi.unstubAllGlobals();
});

// ---------------------------------------------------------------------------
// A1–A3: SkipToContent
// ---------------------------------------------------------------------------

describe("A1 — SkipToContent renders correct href and accessible text", () => {
  it("renders an anchor with href='#main-content'", async () => {
    const { SkipToContent } = await import(
      "../../components/layout/SkipToContent"
    );
    const { container } = render(<SkipToContent />);
    const link = container.querySelector('a[href="#main-content"]');
    expect(link).not.toBeNull();
  });

  it("skip link text is 'Skip to main content'", async () => {
    const { SkipToContent } = await import(
      "../../components/layout/SkipToContent"
    );
    const { container } = render(<SkipToContent />);
    const link = container.querySelector('a[href="#main-content"]');
    expect(link?.textContent).toBe("Skip to main content");
  });
});

describe("A2 — SkipToContent passes axe audit", () => {
  it("skip link with target main passes axe audit", async () => {
    const { SkipToContent } = await import(
      "../../components/layout/SkipToContent"
    );
    const { container } = render(
      <div>
        <SkipToContent />
        <main id="main-content">
          <p>Main content here</p>
        </main>
      </div>,
    );
    await expect(checkA11y(container)).resolves.not.toThrow();
  });
});

describe("A3 — SkipToContent is first focusable element in DOM order", () => {
  it("skip link precedes all buttons and inputs in tab order", async () => {
    const { SkipToContent } = await import(
      "../../components/layout/SkipToContent"
    );
    const { container } = render(
      <div>
        <SkipToContent />
        <button type="button">Settings</button>
        <input type="text" placeholder="Search" />
        <main id="main-content">
          <button type="button">Send</button>
        </main>
      </div>,
    );

    const skipLink = container.querySelector('a[href="#main-content"]');
    expect(skipLink).not.toBeNull();

    const focusable = container.querySelectorAll(
      'a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])',
    );

    expect(focusable[0]).toBe(skipLink);
    expect(focusable.length).toBeGreaterThan(1);
  });
});

// ---------------------------------------------------------------------------
// A4–A5: SettingsPanel dialog accessibility
//
// NOTE on mocking: "../../components/settings/SettingsPanel" is hoisted-mocked
// to () => null for the Shell tests (A12/A13). vi.importActual() bypasses that
// mock and loads the real module, enabling these tests to verify the ARIA
// contract of the real SettingsPanel implementation.
// ---------------------------------------------------------------------------

describe("A4 — SettingsPanel dialog has accessible name", () => {
  it("open dialog has aria-label='Settings' on the DialogContent", async () => {
    const { SettingsPanel: RealSettingsPanel } = await vi.importActual<
      typeof import("../../components/settings/SettingsPanel")
    >("../../components/settings/SettingsPanel");
    render(<RealSettingsPanel open={true} onOpenChange={vi.fn()} />);
    const dialog = screen.queryByRole("dialog");
    expect(dialog).not.toBeNull();
    expect(dialog?.getAttribute("aria-label")).toBe("Settings");
  });

  it("open dialog includes a DialogTitle element with text 'Settings'", async () => {
    const { SettingsPanel: RealSettingsPanel } = await vi.importActual<
      typeof import("../../components/settings/SettingsPanel")
    >("../../components/settings/SettingsPanel");
    render(<RealSettingsPanel open={true} onOpenChange={vi.fn()} />);
    // DialogTitle is sr-only but present in DOM — queryByText works regardless
    const title = screen.queryByText("Settings");
    expect(title).not.toBeNull();
  });
});

describe("A5 — SettingsPanel passes axe audit when open", () => {
  it("open SettingsPanel container passes axe audit", async () => {
    const { SettingsPanel: RealSettingsPanel } = await vi.importActual<
      typeof import("../../components/settings/SettingsPanel")
    >("../../components/settings/SettingsPanel");
    const { container } = render(
      <RealSettingsPanel open={true} onOpenChange={vi.fn()} />,
    );
    await expect(checkA11y(container)).resolves.not.toThrow();
  });
});

// ---------------------------------------------------------------------------
// A6–A7: MarkdownRenderer axe audit
// ---------------------------------------------------------------------------

describe("A6 — MarkdownRenderer passes axe audit for standard content", () => {
  it("headings, list, code block, and link pass axe", async () => {
    const { MarkdownRenderer } = await import(
      "../../components/chat/MarkdownRenderer"
    );

    const sampleMarkdown = [
      "## Section heading",
      "",
      "A paragraph with **bold** and _italic_ text.",
      "",
      "- List item one",
      "- List item two",
      "",
      "```js",
      "const x = 1;",
      "```",
      "",
      "[A link](https://example.com)",
    ].join("\n");

    const { container } = render(
      <MarkdownRenderer content={sampleMarkdown} isStreaming={false} />,
    );
    await expect(checkA11y(container)).resolves.not.toThrow();
  });
});

describe("A7 — MarkdownRenderer GFM table passes axe audit", () => {
  it("complete GFM table (with separator row) passes axe", async () => {
    const { MarkdownRenderer } = await import(
      "../../components/chat/MarkdownRenderer"
    );

    const tableMarkdown = [
      "| Column A | Column B |",
      "|----------|----------|",
      "| Value 1  | Value 2  |",
    ].join("\n");

    const { container } = render(
      <MarkdownRenderer content={tableMarkdown} isStreaming={false} />,
    );
    await expect(checkA11y(container)).resolves.not.toThrow();
  });
});

// ---------------------------------------------------------------------------
// A8: HtmlRenderer code view axe audit
// ---------------------------------------------------------------------------

describe("A8 — HtmlRenderer code view passes axe audit", () => {
  it("previewMode='code' renders an accessible pre/code block", async () => {
    const { default: HtmlRenderer } = await import(
      "../../components/artifact/renderers/HtmlRenderer"
    );

    const { container } = render(
      <HtmlRenderer
        content="<p>Hello world</p>"
        artifactId="art_a11y_01"
        previewMode="code"
      />,
    );

    expect(container.querySelector("pre")).not.toBeNull();
    await expect(checkA11y(container)).resolves.not.toThrow();
  });
});

// ---------------------------------------------------------------------------
// A9: Negative test — unlabelled icon button fails axe
// ---------------------------------------------------------------------------

describe("A9 — icon-only button without aria-label fails axe audit (negative test)", () => {
  it("axe reports button-name violation for an SVG-only button with no label", async () => {
    const { container } = render(
      <div role="main">
        <button type="button">
          <svg aria-hidden="true" width="16" height="16">
            <rect width="16" height="16" />
          </svg>
        </button>
      </div>,
    );

    let caught: Error | null = null;
    try {
      await checkA11y(container);
    } catch (err) {
      caught = err as Error;
    }
    expect(caught).not.toBeNull();
    expect(caught?.message).toMatch(/accessibility violation/i);
  });
});

// ---------------------------------------------------------------------------
// A10–A11: useReducedMotion hook
// ---------------------------------------------------------------------------

describe("A10 — useReducedMotion returns true when reduced motion is active", () => {
  it("returns true when matchMedia matches prefers-reduced-motion", async () => {
    vi.stubGlobal("matchMedia", vi.fn(() => makeMqlMock(true)));
    const { useReducedMotion } = await import(
      "../../hooks/use-reduced-motion"
    );
    const { result } = renderHook(() => useReducedMotion());
    expect(result.current).toBe(true);
  });
});

describe("A11 — useReducedMotion returns false when no motion preference", () => {
  it("returns false when matchMedia does not match prefers-reduced-motion", async () => {
    vi.stubGlobal("matchMedia", vi.fn(() => makeMqlMock(false)));
    const { useReducedMotion } = await import(
      "../../hooks/use-reduced-motion"
    );
    const { result } = renderHook(() => useReducedMotion());
    expect(result.current).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// A12–A13: Shell landmark invariants
// ---------------------------------------------------------------------------

describe("A12 — Shell renders exactly one main landmark", () => {
  it("exactly one element with role='main' in the rendered Shell", async () => {
    const { Shell } = await import("../../components/layout/Shell");
    const { container } = render(<Shell />);
    const mainElements = container.querySelectorAll("[role='main']");
    // WCAG 2.1: exactly one main landmark per page
    expect(mainElements.length).toBe(1);
  });
});

describe("A13 — Shell navigation landmark has correct label", () => {
  it("Shell renders nav with aria-label='Conversation history'", async () => {
    const { Shell } = await import("../../components/layout/Shell");
    render(<Shell />);
    const nav = screen.queryByRole("navigation", {
      name: "Conversation history",
    });
    expect(nav).not.toBeNull();
  });
});

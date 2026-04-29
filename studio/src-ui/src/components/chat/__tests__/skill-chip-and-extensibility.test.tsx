/**
 * TDD tests for Phase 16 Task 7: SkillChip + extensibility IPC wiring.
 *
 * Tests:
 * 1. test_skill_chip_renders_name         — SkillChip shows the skill name
 * 2. test_skill_chip_shows_puzzle_icon    — SkillChip renders the Puzzle lucide icon
 * 3. test_slash_menu_loads_custom_commands_from_ipc — SlashMenu calls commandList() on open
 * 4. test_agent_mention_shows_named_agents — MentionMenu calls agentList() when agents selected
 * 5. test_skill_chip_tooltip_on_hover     — SkillChip tooltip appears on mouse enter
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor, act } from "@testing-library/react";

// ---------------------------------------------------------------------------
// jsdom polyfills — cmdk (Command component) uses ResizeObserver + scrollIntoView
// ---------------------------------------------------------------------------

if (typeof globalThis.ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class ResizeObserver {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}

if (typeof Element.prototype.scrollIntoView === "undefined") {
  Element.prototype.scrollIntoView = () => {};
}

// ---------------------------------------------------------------------------
// Tauri API mocks — required before any component import that touches @tauri-apps
// ---------------------------------------------------------------------------

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
  once: vi.fn().mockResolvedValue(() => {}),
  emit: vi.fn().mockResolvedValue(undefined),
}));

// ---------------------------------------------------------------------------
// IPC bindings mock — hoisted so dynamic imports inside components resolve here
// ---------------------------------------------------------------------------

const mockCommandList = vi.fn();
const mockAgentList = vi.fn();
const mockArtifactList = vi.fn().mockResolvedValue({ status: "ok", data: [] });

vi.mock("../../../ipc/bindings", () => ({
  commands: {
    commandList: mockCommandList,
    agentList: mockAgentList,
    artifactList: mockArtifactList,
  },
}));

// Also mock the session store used inside MentionMenu's artifact fetch
vi.mock("../../../stores/session-store", () => ({
  useSessionStore: {
    getState: () => ({ sessions: [], activeSessionId: null }),
    subscribe: vi.fn(),
  },
}));

// Import SkillChip after polyfills/mocks are registered
import { SkillChip } from "../SkillChip";

// ---------------------------------------------------------------------------
// Test 1: test_skill_chip_renders_name
// ---------------------------------------------------------------------------

describe("test_skill_chip_renders_name", () => {
  it("renders the skill name text inside the chip", () => {
    render(<SkillChip skillName="code-reviewer" />);
    const nameEl = screen.getByTestId("skill-chip-name");
    expect(nameEl).toBeInTheDocument();
    expect(nameEl.textContent).toBe("code-reviewer");
  });
});

// ---------------------------------------------------------------------------
// Test 2: test_skill_chip_shows_puzzle_icon
// ---------------------------------------------------------------------------

describe("test_skill_chip_shows_puzzle_icon", () => {
  it("renders a puzzle icon (SVG) inside the chip", () => {
    render(<SkillChip skillName="researcher" />);
    const icon = screen.getByTestId("skill-chip-icon");
    expect(icon).toBeInTheDocument();
    const chip = screen.getByTestId("skill-chip");
    expect(chip).toContainElement(icon);
  });
});

// ---------------------------------------------------------------------------
// Test 3: test_slash_menu_loads_custom_commands_from_ipc
// ---------------------------------------------------------------------------

describe("test_slash_menu_loads_custom_commands_from_ipc", () => {
  beforeEach(() => {
    mockCommandList.mockResolvedValue({
      status: "ok",
      data: [
        {
          name: "review",
          description: "Code review session",
          args: ["target_file"],
          model: null,
        },
        {
          name: "summarize",
          description: "Summarize a file",
          args: [],
          model: "claude-haiku-4-5",
        },
      ],
    });
  });

  afterEach(() => {
    vi.clearAllMocks();
  });

  it("calls commandList() from IPC when slash menu opens", async () => {
    const { SlashMenu } = await import("../SlashMenu");
    const anchorRef = { current: document.createElement("div") };

    render(
      <SlashMenu
        open={true}
        onClose={vi.fn()}
        onSelect={vi.fn()}
        anchorRef={anchorRef}
      />
    );

    await waitFor(() => {
      expect(mockCommandList).toHaveBeenCalledOnce();
    });
  });

  it("renders custom commands in the slash menu after IPC load", async () => {
    const { SlashMenu } = await import("../SlashMenu");
    const anchorRef = { current: document.createElement("div") };

    render(
      <SlashMenu
        open={true}
        onClose={vi.fn()}
        onSelect={vi.fn()}
        anchorRef={anchorRef}
      />
    );

    await waitFor(() => {
      // The custom commands list from IPC should be populated
      expect(mockCommandList).toHaveBeenCalledOnce();
    });
    // The "review" command should appear after IPC load
    await waitFor(() => {
      expect(screen.queryByText("review")).toBeTruthy();
    });
  });
});

// ---------------------------------------------------------------------------
// Test 4: test_agent_mention_shows_named_agents
// ---------------------------------------------------------------------------

describe("test_agent_mention_shows_named_agents", () => {
  beforeEach(() => {
    mockAgentList.mockResolvedValue({
      status: "ok",
      data: [
        {
          name: "researcher",
          description: "Finds relevant information",
          model: "claude-haiku-4-5",
          system_prompt: "You are a researcher.",
        },
        {
          name: "verifier",
          description: "Verifies code correctness",
          model: "claude-sonnet-4-6",
          system_prompt: "You are a verifier.",
        },
      ],
    });
  });

  afterEach(() => {
    vi.clearAllMocks();
  });

  it("calls agentList() from IPC when the agents category is selected", async () => {
    const { MentionMenu } = await import("../MentionMenu");
    const anchorRef = { current: document.createElement("div") };

    render(
      <MentionMenu
        open={true}
        onClose={vi.fn()}
        onSelect={vi.fn()}
        anchorRef={anchorRef}
        initialCategory={null}
      />
    );

    // The "Agents" category item must be visible in the category list
    await waitFor(() => {
      expect(screen.queryByText("Agents")).toBeTruthy();
    });

    // Click to navigate into the agents category
    const agentsItem = screen.getByText("Agents");
    await act(async () => {
      fireEvent.click(agentsItem);
    });

    await waitFor(() => {
      expect(mockAgentList).toHaveBeenCalledOnce();
    });
  });
});

// ---------------------------------------------------------------------------
// Test 5: test_skill_chip_tooltip_on_hover
// ---------------------------------------------------------------------------

describe("test_skill_chip_tooltip_on_hover", () => {
  it("shows tooltip on mouse enter and hides on mouse leave", async () => {
    render(<SkillChip skillName="summarizer" />);
    const chip = screen.getByTestId("skill-chip");

    // Tooltip should not be visible initially
    expect(screen.queryByTestId("skill-chip-tooltip")).toBeNull();

    // Mouse enter shows tooltip
    await act(async () => {
      fireEvent.mouseEnter(chip);
    });
    const tooltip = screen.getByTestId("skill-chip-tooltip");
    expect(tooltip).toBeInTheDocument();
    expect(tooltip.textContent).toBe("Skill active for this turn");

    // Mouse leave hides tooltip
    await act(async () => {
      fireEvent.mouseLeave(chip);
    });
    expect(screen.queryByTestId("skill-chip-tooltip")).toBeNull();
  });
});

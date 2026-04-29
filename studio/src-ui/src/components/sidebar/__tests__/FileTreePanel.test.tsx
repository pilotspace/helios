/**
 * Tests for FileTreePanel Repo Intel section (Phase 14b T6).
 *
 * 4 tests:
 * 1. shows "No git repo" when has_project_repo=false
 * 2. shows branch name badge when has_project_repo=true
 * 3. shows amber dirty dot when dirty=true
 * 4. no dirty dot when dirty=false
 */
import { describe, it, expect, beforeEach, vi, type Mock } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";

// ---------------------------------------------------------------------------
// Mock IPC bindings
// ---------------------------------------------------------------------------
vi.mock("../../../ipc/bindings", () => ({
  commands: {
    projectOpen: vi.fn(),
    projectCreateWorkspace: vi.fn(),
    projectCreateScratch: vi.fn(),
    projectListRecents: vi.fn(),
    projectPinRecent: vi.fn(),
    projectUnpinRecent: vi.fn(),
    projectRemoveRecent: vi.fn(),
    projectReadLocalSetting: vi.fn(),
    projectWriteLocalSetting: vi.fn(),
    projectReadHeliosMd: vi.fn(),
    projectWriteHeliosMd: vi.fn(),
    repoIntelGet: vi.fn(),
  },
}));

// ---------------------------------------------------------------------------
// Mock workspace store — inject a live project so panel renders repo section
// ---------------------------------------------------------------------------
vi.mock("../../../stores/workspace-store", () => ({
  useWorkspaceStore: vi.fn(),
}));

import { FileTreePanel } from "../FileTreePanel";
import { useWorkspaceStore } from "../../../stores/workspace-store";
import { commands } from "../../../ipc/bindings";

const mockProject = {
  path: "/home/user/my-project",
  name: "my-project",
  has_helios: true,
  helios_md_exists: false,
};

function makeRepoIntelOk(overrides: Partial<{
  has_project_repo: boolean;
  branch: string;
  head_sha: string;
  dirty: boolean;
  recent_commits: number;
  languages: { language: string; count: number }[];
  top_dirs: string[];
}> = {}) {
  return {
    status: "ok" as const,
    data: {
      has_project_repo: true,
      branch: "main",
      head_sha: "abc1234",
      dirty: false,
      recent_commits: 42,
      languages: [],
      top_dirs: [],
      ...overrides,
    },
  };
}

describe("FileTreePanel — Repo Intel section", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // Default: project is open
    (useWorkspaceStore as unknown as Mock).mockImplementation(
      (selector: (s: { currentProject: typeof mockProject }) => unknown) =>
        selector({ currentProject: mockProject })
    );
  });

  // ── 1. test_shows_no_repo_when_has_project_repo_false ──

  it("shows 'No git repo' when has_project_repo is false", async () => {
    (commands.repoIntelGet as Mock).mockResolvedValue({
      status: "ok",
      data: {
        has_project_repo: false,
        branch: "",
        head_sha: "",
        dirty: false,
        recent_commits: 0,
        languages: [],
        top_dirs: [],
      },
    });

    render(<FileTreePanel />);

    await waitFor(() => {
      expect(screen.getByTestId("repo-intel-no-repo")).toBeDefined();
    });
    expect(screen.getByTestId("repo-intel-no-repo").textContent).toBe(
      "No git repo"
    );
    expect(screen.queryByTestId("repo-intel-branch")).toBeNull();
  });

  // ── 2. test_shows_branch_name ──

  it("shows branch name badge when repo is present", async () => {
    (commands.repoIntelGet as Mock).mockResolvedValue(
      makeRepoIntelOk({ branch: "feature/my-branch" })
    );

    render(<FileTreePanel />);

    await waitFor(() => {
      expect(screen.getByTestId("repo-intel-branch")).toBeDefined();
    });
    expect(screen.getByTestId("repo-intel-branch").textContent).toBe(
      "feature/my-branch"
    );
  });

  // ── 3. test_shows_dirty_indicator ──

  it("shows amber dirty dot when dirty=true", async () => {
    (commands.repoIntelGet as Mock).mockResolvedValue(
      makeRepoIntelOk({ dirty: true })
    );

    render(<FileTreePanel />);

    await waitFor(() => {
      expect(screen.getByTestId("repo-intel-dirty-dot")).toBeDefined();
    });
  });

  // ── 4. test_shows_clean_when_not_dirty ──

  it("does not render dirty dot when dirty=false", async () => {
    (commands.repoIntelGet as Mock).mockResolvedValue(
      makeRepoIntelOk({ dirty: false })
    );

    render(<FileTreePanel />);

    await waitFor(() => {
      // Wait until branch is rendered (repo intel loaded)
      expect(screen.getByTestId("repo-intel-branch")).toBeDefined();
    });
    expect(screen.queryByTestId("repo-intel-dirty-dot")).toBeNull();
  });
});

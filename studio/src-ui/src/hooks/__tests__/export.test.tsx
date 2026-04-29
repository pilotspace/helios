/**
 * RED gate tests for ExportDialog component (SET-07).
 *
 * Tests the export dialog that allows users to export sessions as
 * Markdown or JSON via download (tauri-plugin-dialog + fs) or clipboard.
 *
 * Mock surface:
 * - @/ipc/bindings: commands.sessionExport
 * - @tauri-apps/plugin-dialog: save
 * - @tauri-apps/plugin-fs: writeTextFile
 * - navigator.clipboard.writeText
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ExportDialog } from "@/components/chat/ExportDialog";

// ---------------------------------------------------------------------------
// Mocks
// ---------------------------------------------------------------------------

const mockSessionExport = vi.fn();

vi.mock("@/ipc/bindings", () => ({
  commands: {
    sessionExport: (...args: unknown[]) => mockSessionExport(...args),
  },
}));

const mockSave = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: (...args: unknown[]) => mockSave(...args),
}));

const mockWriteTextFile = vi.fn();
vi.mock("@tauri-apps/plugin-fs", () => ({
  writeTextFile: (...args: unknown[]) => mockWriteTextFile(...args),
}));

// sonner toast mock
const mockToast = vi.fn();
vi.mock("sonner", () => ({
  toast: Object.assign(
    (...args: unknown[]) => mockToast(...args),
    {
      success: (...args: unknown[]) => mockToast(...args),
      error: (...args: unknown[]) => mockToast(...args),
    },
  ),
}));

// Clipboard mock
const mockClipboardWrite = vi.fn().mockResolvedValue(undefined);

beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(navigator, {
    clipboard: { writeText: mockClipboardWrite },
  });
});

afterEach(() => {
  vi.restoreAllMocks();
});

// ---------------------------------------------------------------------------
// Default mock returns
// ---------------------------------------------------------------------------

const EXPORT_RESULT = {
  status: "ok" as const,
  data: {
    content: "# Session Export\n\nHello world",
    filename_hint: "my-chat-2026-04-29.md",
    mime_type: "text/markdown",
  },
};

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("ExportDialog", () => {
  const defaultProps = {
    open: true,
    onOpenChange: vi.fn(),
    sessionId: "sess-123",
  };

  it("renders format options (Markdown and JSON)", () => {
    render(<ExportDialog {...defaultProps} />);

    expect(screen.getByText("Markdown")).toBeInTheDocument();
    expect(screen.getByText("JSON")).toBeInTheDocument();
  });

  it("calls session_export on download with active format", async () => {
    mockSessionExport.mockResolvedValue(EXPORT_RESULT);
    mockSave.mockResolvedValue("/tmp/export.md");
    mockWriteTextFile.mockResolvedValue(undefined);

    render(<ExportDialog {...defaultProps} />);

    const downloadBtn = screen.getByRole("button", { name: /download/i });
    await userEvent.click(downloadBtn);

    await waitFor(() => {
      expect(mockSessionExport).toHaveBeenCalledWith("sess-123", "Markdown");
    });

    await waitFor(() => {
      expect(mockSave).toHaveBeenCalled();
      expect(mockWriteTextFile).toHaveBeenCalledWith(
        "/tmp/export.md",
        EXPORT_RESULT.data.content,
      );
    });
  });

  it("copies to clipboard and shows toast", async () => {
    mockSessionExport.mockResolvedValue(EXPORT_RESULT);

    render(<ExportDialog {...defaultProps} />);

    const copyBtn = screen.getByRole("button", { name: /copy to clipboard/i });
    await userEvent.click(copyBtn);

    await waitFor(() => {
      expect(mockClipboardWrite).toHaveBeenCalledWith(
        EXPORT_RESULT.data.content,
      );
    });

    await waitFor(() => {
      expect(mockToast).toHaveBeenCalled();
    });
  });

  it("switches format when JSON option is clicked", async () => {
    mockSessionExport.mockResolvedValue({
      status: "ok",
      data: {
        content: '{"messages":[]}',
        filename_hint: "my-chat-2026-04-29.json",
        mime_type: "application/json",
      },
    });
    mockSave.mockResolvedValue("/tmp/export.json");
    mockWriteTextFile.mockResolvedValue(undefined);

    render(<ExportDialog {...defaultProps} />);

    // Click JSON option
    const jsonOption = screen.getByText("JSON");
    await userEvent.click(jsonOption);

    // Verify JSON is visually active (aria-pressed or data-state)
    expect(jsonOption.closest("[data-state='active']") ?? jsonOption.closest("[aria-pressed='true']")).toBeTruthy();

    // Now download — should use Json format
    const downloadBtn = screen.getByRole("button", { name: /download/i });
    await userEvent.click(downloadBtn);

    await waitFor(() => {
      expect(mockSessionExport).toHaveBeenCalledWith("sess-123", "Json");
    });
  });

  it("calls onOpenChange(false) when Escape is pressed", async () => {
    const onOpenChange = vi.fn();
    render(<ExportDialog {...defaultProps} onOpenChange={onOpenChange} />);

    // Radix Dialog closes on Escape by default and calls onOpenChange
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });

    await waitFor(() => {
      expect(onOpenChange).toHaveBeenCalledWith(false);
    });
  });
});

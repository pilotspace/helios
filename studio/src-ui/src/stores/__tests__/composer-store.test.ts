/**
 * RED gate tests for useComposerStore.
 *
 * Tests composer state including attachment limit enforcement (T-03-02).
 */
import { describe, it, expect, beforeEach } from "vitest";
import { useComposerStore } from "../composer-store";
import type { Attachment, MentionChip } from "../../types/chat";

const makeImage = (id: string): Attachment => ({
  id,
  type: "image",
  name: `image-${id}.jpg`,
  size: 1024,
  mimeType: "image/jpeg",
});

const makeFile = (id: string): Attachment => ({
  id,
  type: "file",
  name: `doc-${id}.md`,
  size: 512,
  mimeType: "text/markdown",
});

const makeChip = (id: string): MentionChip => ({
  id,
  category: "files",
  label: `file-${id}`,
  value: `/path/to/${id}`,
});

describe("useComposerStore", () => {
  beforeEach(() => {
    useComposerStore.getState().reset();
  });

  it("initial state has empty text, no attachments, no chips, menus closed", () => {
    const s = useComposerStore.getState();
    expect(s.text).toBe("");
    expect(s.attachments).toHaveLength(0);
    expect(s.mentionChips).toHaveLength(0);
    expect(s.isSlashMenuOpen).toBe(false);
    expect(s.isMentionMenuOpen).toBe(false);
  });

  it("setText updates text", () => {
    useComposerStore.getState().setText("hello");
    expect(useComposerStore.getState().text).toBe("hello");
  });

  it("canSend returns true when text is non-empty", () => {
    useComposerStore.getState().setText("  hi  ");
    expect(useComposerStore.getState().canSend()).toBe(true);
  });

  it("canSend returns false when text is blank and no attachments", () => {
    useComposerStore.getState().setText("   ");
    expect(useComposerStore.getState().canSend()).toBe(false);
  });

  it("canSend returns true when attachments present even with blank text", () => {
    useComposerStore.getState().addAttachment(makeImage("i1"));
    expect(useComposerStore.getState().canSend()).toBe(true);
  });

  it("addAttachment appends to attachments list and returns true", () => {
    const result = useComposerStore.getState().addAttachment(makeImage("i2"));
    expect(result).toBe(true);
    expect(useComposerStore.getState().attachments).toHaveLength(1);
  });

  it("addAttachment enforces MAX_IMAGE_ATTACHMENTS=10 for images (T-03-02)", () => {
    for (let i = 0; i < 10; i++) {
      const r = useComposerStore.getState().addAttachment(makeImage(`img-${i}`));
      expect(r).toBe(true);
    }
    // 11th image must be rejected
    const overflow = useComposerStore.getState().addAttachment(makeImage("overflow"));
    expect(overflow).toBe(false);
    expect(useComposerStore.getState().attachments).toHaveLength(10);
  });

  it("addAttachment does not apply image limit to file-type attachments", () => {
    for (let i = 0; i < 10; i++) {
      useComposerStore.getState().addAttachment(makeImage(`img-${i}`));
    }
    // A file attachment can still be added after 10 images
    const fileResult = useComposerStore.getState().addAttachment(makeFile("doc1"));
    expect(fileResult).toBe(true);
    expect(useComposerStore.getState().attachments).toHaveLength(11);
  });

  it("removeAttachment removes by id", () => {
    useComposerStore.getState().addAttachment(makeImage("rm1"));
    useComposerStore.getState().addAttachment(makeImage("rm2"));
    useComposerStore.getState().removeAttachment("rm1");
    const ids = useComposerStore.getState().attachments.map((a) => a.id);
    expect(ids).toEqual(["rm2"]);
  });

  it("addChip appends to mentionChips", () => {
    useComposerStore.getState().addChip(makeChip("c1"));
    expect(useComposerStore.getState().mentionChips).toHaveLength(1);
  });

  it("removeChip removes by id", () => {
    useComposerStore.getState().addChip(makeChip("c2"));
    useComposerStore.getState().addChip(makeChip("c3"));
    useComposerStore.getState().removeChip("c2");
    expect(useComposerStore.getState().mentionChips.map((c) => c.id)).toEqual(["c3"]);
  });

  it("setSlashMenuOpen controls isSlashMenuOpen", () => {
    useComposerStore.getState().setSlashMenuOpen(true);
    expect(useComposerStore.getState().isSlashMenuOpen).toBe(true);
    useComposerStore.getState().setSlashMenuOpen(false);
    expect(useComposerStore.getState().isSlashMenuOpen).toBe(false);
  });

  it("setMentionMenuOpen controls isMentionMenuOpen", () => {
    useComposerStore.getState().setMentionMenuOpen(true);
    expect(useComposerStore.getState().isMentionMenuOpen).toBe(true);
  });

  it("reset clears all state", () => {
    useComposerStore.getState().setText("draft text");
    useComposerStore.getState().addAttachment(makeImage("r1"));
    useComposerStore.getState().addChip(makeChip("r2"));
    useComposerStore.getState().setSlashMenuOpen(true);
    useComposerStore.getState().reset();
    const s = useComposerStore.getState();
    expect(s.text).toBe("");
    expect(s.attachments).toHaveLength(0);
    expect(s.mentionChips).toHaveLength(0);
    expect(s.isSlashMenuOpen).toBe(false);
    expect(s.isMentionMenuOpen).toBe(false);
  });
});

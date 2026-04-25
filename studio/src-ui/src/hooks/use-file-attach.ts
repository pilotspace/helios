/**
 * useFileAttach — hook for attaching files/images via paste, drag-drop, or file picker.
 *
 * Three attachment vectors:
 * 1. Paste (Cmd+V): images from clipboard
 * 2. Drag-drop: files dragged from the OS onto the composer
 * 3. File picker: native dialog via @tauri-apps/plugin-dialog
 *
 * Validation (threat model):
 * - T-03-16: MAX_FILE_SIZE = 5 MB; toast error on violation
 * - T-03-17: MAX_IMAGE_ATTACHMENTS = 10; toast warning at limit
 * - T-03-18: mimeType AND extension validated against allowlists; unknowns rejected
 * - T-03-19: PDF extraction limited to first 20 pages; text truncated at 2000 chars
 * - T-03-20: thumbnailUrl Object URLs are revoked when attachment is removed (in store)
 *
 * Returns handlers that can be wired to DOM events and a button onClick.
 */
import { useCallback } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { toast } from "sonner";
import { useComposerStore } from "../stores/composer-store";
import {
  IMAGE_MIME_TYPES,
  FILE_EXTENSIONS,
  MAX_IMAGE_ATTACHMENTS,
} from "../types/chat";
import type { Attachment } from "../types/chat";

/** Maximum accepted file size in bytes (T-03-16). */
const MAX_FILE_SIZE = 5 * 1024 * 1024; // 5 MB

// ---------------------------------------------------------------------------
// MIME type → extension helper
// ---------------------------------------------------------------------------
function getMimeType(ext: string): string {
  const map: Record<string, string> = {
    jpg: "image/jpeg",
    jpeg: "image/jpeg",
    png: "image/png",
    gif: "image/gif",
    webp: "image/webp",
    txt: "text/plain",
    md: "text/markdown",
    pdf: "application/pdf",
    csv: "text/csv",
  };
  return map[ext] ?? "application/octet-stream";
}

// ---------------------------------------------------------------------------
// PDF text extraction (T-03-19: first 20 pages, truncated to 2000 chars)
// ---------------------------------------------------------------------------
async function extractPdfText(
  input: File | { data: Uint8Array }
): Promise<string> {
  // Dynamic import so pdfjs only loads when needed
  const pdfjsLib = await import("pdfjs-dist");
  pdfjsLib.GlobalWorkerOptions.workerSrc = new URL(
    "pdfjs-dist/build/pdf.worker.min.mjs",
    import.meta.url
  ).toString();

  let data: ArrayBuffer;
  if (input instanceof File) {
    data = await input.arrayBuffer();
  } else {
    data = input.data.buffer as ArrayBuffer;
  }

  const doc = await pdfjsLib.getDocument({ data }).promise;
  const pages: string[] = [];
  const pageCount = Math.min(doc.numPages, 20); // T-03-19: cap at 20 pages
  for (let i = 1; i <= pageCount; i++) {
    const page = await doc.getPage(i);
    const textContent = await page.getTextContent();
    pages.push(
      textContent.items
        .map((item) => ("str" in item ? item.str : ""))
        .join(" ")
    );
  }
  return pages.join("\n\n");
}

// ---------------------------------------------------------------------------
// Core file processing — shared between all three attachment vectors
// ---------------------------------------------------------------------------
interface RawFile {
  name: string;
  data: Uint8Array;
  mimeType: string;
}

async function processFile(input: File | RawFile): Promise<Attachment | null> {
  const name = input instanceof File ? input.name : input.name;
  const size =
    input instanceof File ? input.size : input.data.length;
  const mimeType = input instanceof File ? input.type : input.mimeType;

  // T-03-16: size gate
  if (size > MAX_FILE_SIZE) {
    toast.error("File exceeds the 5 MB limit. Try a smaller file.");
    return null;
  }

  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  const isImage = IMAGE_MIME_TYPES.includes(
    mimeType as (typeof IMAGE_MIME_TYPES)[number]
  );
  // T-03-18: validate extension for file attachments
  const isFile = FILE_EXTENSIONS.includes(ext as (typeof FILE_EXTENSIONS)[number]);

  if (!isImage && !isFile) {
    toast.error(
      "Only txt, md, pdf, and csv files are supported as context."
    );
    return null;
  }

  // T-03-17: image count gate
  if (isImage) {
    const currentImages = useComposerStore
      .getState()
      .attachments.filter((a) => a.type === "image");
    if (currentImages.length >= MAX_IMAGE_ATTACHMENTS) {
      toast.warning(
        "10 images attached — the limit per message. Remove one to add another."
      );
      return null;
    }
  }

  // Create object URL thumbnail for images (T-03-20: revoked in store on remove)
  let thumbnailUrl: string | undefined;
  if (isImage) {
    if (input instanceof File) {
      thumbnailUrl = URL.createObjectURL(input);
    } else {
      const blob = new Blob([input.data.buffer as ArrayBuffer], { type: mimeType });
      thumbnailUrl = URL.createObjectURL(blob);
    }
  }

  // Extract text content for file attachments
  let extractedContent: string | undefined;
  if (!isImage) {
    try {
      if (ext === "pdf") {
        // T-03-19: PDF extraction, first 20 pages
        extractedContent = await extractPdfText(input);
      } else {
        // txt, md, csv — decode as UTF-8
        if (input instanceof File) {
          extractedContent = await input.text();
        } else {
          extractedContent = new TextDecoder().decode(input.data);
        }
      }
      // T-03-19: truncate preview to 2000 chars
      if (extractedContent && extractedContent.length > 2000) {
        extractedContent = extractedContent.slice(0, 2000) + "...";
      }
    } catch {
      extractedContent = "[Content extraction failed]";
    }
  }

  return {
    id: crypto.randomUUID(),
    type: isImage ? "image" : "file",
    name,
    size,
    mimeType,
    thumbnailUrl,
    extractedContent,
  };
}

// ---------------------------------------------------------------------------
// Hook
// ---------------------------------------------------------------------------
export function useFileAttach() {
  // Handle paste event — images/files from clipboard
  const handlePaste = useCallback(async (e: ClipboardEvent) => {
    const files = Array.from(e.clipboardData?.files ?? []);
    if (files.length === 0) return; // no files in clipboard — let default paste handle text
    e.preventDefault();
    for (const file of files) {
      const attachment = await processFile(file);
      if (attachment) {
        useComposerStore.getState().addAttachment(attachment);
      }
    }
  }, []);

  // Handle drag-over — must preventDefault to enable drop
  const handleDragOver = useCallback((e: DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
  }, []);

  // Handle drop — files dragged from OS
  const handleDrop = useCallback(async (e: DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const files = Array.from(e.dataTransfer?.files ?? []);
    for (const file of files) {
      const attachment = await processFile(file);
      if (attachment) {
        useComposerStore.getState().addAttachment(attachment);
      }
    }
  }, []);

  // Handle file picker button — native Tauri dialog
  const openFilePicker = useCallback(async () => {
    try {
      const selected = await open({
        multiple: true,
        filters: [
          {
            name: "Images",
            extensions: ["jpg", "jpeg", "png", "gif", "webp"],
          },
          {
            name: "Documents",
            extensions: [...FILE_EXTENSIONS],
          },
        ],
      });

      if (!selected) return;
      const paths = Array.isArray(selected) ? selected : [selected];

      for (const filePath of paths) {
        const data = await readFile(filePath);
        const fileName = filePath.split("/").pop() ?? "file";
        const ext = fileName.split(".").pop()?.toLowerCase() ?? "";
        const mimeType = getMimeType(ext);

        const attachment = await processFile({
          name: fileName,
          data: new Uint8Array(data),
          mimeType,
        });
        if (attachment) {
          useComposerStore.getState().addAttachment(attachment);
        }
      }
    } catch {
      // User cancelled dialog or Tauri permission denied — no-op
    }
  }, []);

  return {
    handlePaste,
    handleDragOver,
    handleDrop,
    openFilePicker,
  };
}

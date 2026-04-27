import { useState, useEffect, useRef, useCallback } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import * as pdfjsLib from "pdfjs-dist";

pdfjsLib.GlobalWorkerOptions.workerSrc = new URL(
  "pdfjs-dist/build/pdf.worker.min.mjs",
  import.meta.url,
).toString();

interface PdfRendererProps {
  content: string;
  artifactId: string;
}

export default function PdfRenderer({ content }: PdfRendererProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [numPages, setNumPages] = useState(0);
  const [currentPage, setCurrentPage] = useState(1);
  const [error, setError] = useState<string | null>(null);
  const pdfDocRef = useRef<pdfjsLib.PDFDocumentProxy | null>(null);

  useEffect(() => {
    let cancelled = false;

    async function loadPdf() {
      try {
        const data = Uint8Array.from(atob(content), (c) => c.charCodeAt(0));
        const doc = await pdfjsLib.getDocument({ data }).promise;
        if (cancelled) return;
        pdfDocRef.current = doc;
        setNumPages(doc.numPages);
        setCurrentPage(1);
      } catch {
        if (!cancelled) setError("Failed to load PDF");
      }
    }

    void loadPdf();
    return () => { cancelled = true; };
  }, [content]);

  const renderPage = useCallback(async (pageNum: number) => {
    const doc = pdfDocRef.current;
    const canvas = canvasRef.current;
    if (!doc || !canvas) return;

    try {
      const page = await doc.getPage(pageNum);
      const viewport = page.getViewport({ scale: 1.5 });
      canvas.width = viewport.width;
      canvas.height = viewport.height;

      await page.render({ canvas, viewport }).promise;
    } catch {
      setError(`Failed to render page ${pageNum}`);
    }
  }, []);

  useEffect(() => {
    if (currentPage > 0 && numPages > 0) {
      void renderPage(currentPage);
    }
  }, [currentPage, numPages, renderPage]);

  if (error) {
    return (
      <div
        className="flex items-center justify-center h-full text-[13px]"
        style={{ color: "var(--color-destructive, #D96565)" }}
      >
        {error}
      </div>
    );
  }

  return (
    <div className="flex flex-col h-full">
      {/* Page navigation */}
      {numPages > 1 && (
        <div
          className="flex items-center justify-center gap-[12px] shrink-0 py-[8px]"
          style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
        >
          <button
            onClick={() => setCurrentPage((p) => Math.max(1, p - 1))}
            disabled={currentPage <= 1}
            className="flex items-center justify-center w-[28px] h-[28px] rounded-[6px] hover:bg-[var(--color-bg-raised)] disabled:opacity-30"
            aria-label="Previous page"
          >
            <ChevronLeft size={16} style={{ color: "var(--color-fg-secondary)" }} />
          </button>
          <span
            className="text-[12px] font-mono"
            style={{ color: "var(--color-fg-secondary)" }}
          >
            {currentPage} / {numPages}
          </span>
          <button
            onClick={() => setCurrentPage((p) => Math.min(numPages, p + 1))}
            disabled={currentPage >= numPages}
            className="flex items-center justify-center w-[28px] h-[28px] rounded-[6px] hover:bg-[var(--color-bg-raised)] disabled:opacity-30"
            aria-label="Next page"
          >
            <ChevronRight size={16} style={{ color: "var(--color-fg-secondary)" }} />
          </button>
        </div>
      )}

      {/* Canvas */}
      <div className="flex-1 overflow-auto flex justify-center p-[16px]">
        <canvas
          ref={canvasRef}
          style={{ maxWidth: "100%", height: "auto" }}
          aria-label={`PDF page ${currentPage} of ${numPages}`}
        />
      </div>
    </div>
  );
}

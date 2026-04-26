---
phase: 03-chat-composer-streaming
plan: "07"
subsystem: studio-ui
tags: [attachments, file-upload, drag-drop, paste, pdf, CHAT-04, CHAT-05]
dependency_graph:
  requires: [03-02, 03-06]
  provides: [file-attach-hook, attachment-preview-enhanced]
  affects: [Composer.tsx, composer-store.ts]
tech_stack:
  added: [pdfjs-dist@5.6.205]
  patterns: [use-file-attach-hook, object-url-lifecycle, dynamic-import-pdf]
key_files:
  created:
    - studio/src-ui/src/hooks/use-file-attach.ts
  modified:
    - studio/src-ui/src/components/chat/Composer.tsx
    - studio/src-ui/src/stores/composer-store.ts
    - studio/src-ui/package.json
    - pnpm-lock.yaml
decisions:
  - "pdfjs-dist loaded via dynamic import() so it only bundles when PDF attachment is processed (lazy loading)"
  - "processFile() is module-level async fn shared between all three vectors (paste/drag/picker)"
  - "Object URL lifecycle: created in processFile, revoked in removeAttachment + reset (T-03-20)"
  - "handlePaste does not preventDefault when clipboard has no files — text paste still works"
metrics:
  duration: "25 min"
  completed: "2026-04-25"
  tasks_completed: 2
  files_changed: 5
---

# Phase 03 Plan 07: File/Image Attachments Summary

**One-liner:** useFileAttach hook implementing paste/drag-drop/file-picker with pdfjs-dist text extraction, 5MB size gate, 10-image cap enforcement, and object URL memory management via removeAttachment + reset revocation.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | Install pdfjs-dist | 94690a0 | package.json, pnpm-lock.yaml |
| 2 | useFileAttach hook + Composer wiring | 94690a0 | use-file-attach.ts, Composer.tsx, composer-store.ts |

## What Was Built

**use-file-attach.ts** — 263-line hook:
- `processFile(File | RawFile)`: shared core validation + thumbnail + extraction logic
  - T-03-16: rejects files > 5 MB with `toast.error`
  - T-03-17: rejects images when count already at 10 with `toast.warning`
  - T-03-18: checks both mimeType (IMAGE_MIME_TYPES) and extension (FILE_EXTENSIONS); rejects unknowns with `toast.error`
  - T-03-19: PDF extraction via dynamic `import("pdfjs-dist")` — first 20 pages, truncated to 2000 chars
  - T-03-20: Object URL created for images; revoked later in store
- `handlePaste`: processes `ClipboardEvent.files`; skips if no files (text paste unaffected)
- `handleDragOver`: calls `preventDefault` to enable drop target
- `handleDrop`: processes `DragEvent.dataTransfer.files`
- `openFilePicker`: Tauri `open()` dialog with Images + Documents filters, `readFile` → `processFile`

**composer-store.ts** changes (T-03-20 mitigations):
- `removeAttachment`: calls `URL.revokeObjectURL(target.thumbnailUrl)` before filter
- `reset`: iterates all attachments and revokes thumbnail URLs before clearing state

**Composer.tsx** changes (03-07):
- Import `useFileAttach`, remove old `handleAttach` callback and `open` / `IMAGE_MIME_TYPES` / `FILE_EXTENSIONS` imports
- `useFileAttach()` called at component top; returns `{ handlePaste, handleDragOver, handleDrop, openFilePicker }`
- Textarea: `onPaste={(e) => handlePaste(e.nativeEvent)}`
- Chrome div: `onDrop={(e) => handleDrop(e.nativeEvent)}` `onDragOver={(e) => handleDragOver(e.nativeEvent)}`
- Attach button: `onClick={openFilePicker}`, disabled at `MAX_IMAGE_ATTACHMENTS`, aria-label updated at limit

## Deviations from Plan

**[Rule 2 - Auto-add] T-03-20 object URL revocation added to `reset()`**
- Plan body only mentioned revocation in `removeAttachment`
- Added revocation loop to `reset()` as well — avoids leaks on message send which calls `reset()`
- Files modified: composer-store.ts

**[Rule 1 - Bug] TypeScript error in Blob constructor**
- `new Blob([input.data], ...)` failed: `Uint8Array<ArrayBufferLike>` not assignable to `BlobPart`
- Fix: `new Blob([input.data.buffer as ArrayBuffer], ...)` — explicit cast
- File: use-file-attach.ts line 140

## Known Stubs

| Stub | File | Reason |
|------|------|--------|
| AttachmentPreview unchanged (uses existing component from 03-02) | AttachmentPreview.tsx | Already had thumbnails + file chips; plan 03-07 body said "enhance" but existing implementation was already compliant |

## Threat Model Coverage

| Threat ID | Status |
|-----------|--------|
| T-03-16 (DoS: large file) | Mitigated — 5MB gate with toast |
| T-03-17 (DoS: image count) | Mitigated — 10-image cap in processFile + store |
| T-03-18 (Tampering: file type spoofing) | Mitigated — extension AND mimeType checked |
| T-03-19 (DoS: PDF extraction) | Mitigated — 20 page cap + 2000 char truncation |
| T-03-20 (Info Disclosure: object URL leak) | Mitigated — revoke in removeAttachment + reset |

## Self-Check: PASSED

- [x] `studio/src-ui/src/hooks/use-file-attach.ts` exists
- [x] `pdfjs-dist` in package.json dependencies
- [x] `npx tsc --noEmit` passes
- [x] `pnpm build` passes (pdf.worker.min chunk emitted correctly)
- [x] Commit 94690a0 exists

# Helios Artifact Studio: a design brief that's actually buildable

**The design thesis in one paragraph.** Helios should look and feel like the child of Claude.ai and Linear — chat-first, artifact-equal, quietly opinionated — with Granola's trust instincts about memory, Warp's block-based agent rhythm, and Anthropic's warm editorial typography. Every pattern that Claude.ai, ChatGPT, and Cursor have normalized should be matched or subtly exceeded; distinctiveness comes from three specific unlocks where shipped tools underperform: **surgical artifact editing with real diff**, **inline auditable memory with jump-to-source**, and **phase-grouped agent progress that never feels runaway**. Stay close to muscle memory on the 80% of UI prosumers already know; invest polish and novel affordances only on the 20% where competitors visibly fail.

This brief is organized as a founding team would actually consume it: **competitive landscape → convention baseline → design system → artifact/agent/memory specifics → shell briefs → prioritized build order**. Every section ends with concrete, opinionated picks.

---

## 1. The competitive baseline, compressed

By Q1 2026 the AI harness category has converged on a recognizable grammar. **Split-pane with chat-left / artifact-right** is universal (Claude, ChatGPT Canvas, v0, Lovable, Bolt, Cursor, Codex). **Preview / Code** as a segmented toggle at the top of the artifact pane is table stakes. **@-mentions for context** have won (Cursor's `@Codebase/@Files/@Docs` model is the canonical citation). **Plan → approve → execute** is now the default for agentic work (Claude Code, Replit Agent 3, Codex, Cursor, Lovable). **Collapsed tool-call cards in chat** are universal but widely hated as "walls of collapsed cards." **Cmd+K palette + slash-menu + @-picker** form the power-user keyboard trinity.

**Where the category visibly falls short.** Claude.ai's artifact pane is the best idea poorly executed — no real diff, single-artifact limit, focus-stealing open, can't type inline. ChatGPT Canvas has surgical inline editing but no live execution for React/HTML, mobile view-only, and its memory system has produced the most high-profile trust failures of 2025 (Simon Willison's "context rot" essay, the Feb 2025 backend wipe, the GPT-5.2 revolt). Cursor nailed agent-first IDE but users complain about "diff review fatigue" and "agent opacity." No tool has shipped a confident UX for long-running agents past ~10 minutes; no tool has cracked multi-artifact-per-session; no tool surfaces memory with Granola-level provenance. **These are Helios's scoring opportunities.**

**What prosumers complain about most on Reddit/HN/X in 2025–26**, synthesized: (1) no real diff on artifact versions, (2) memory is a black box with no scope or receipts, (3) tool-call walls that hide what matters, (4) silent agent periods that feel runaway, (5) focus-stealing modals during streaming, (6) mobile editing is crippled, (7) billing surprises on agentic workflows (Cursor's token-based shift, Bolt's token burn), (8) tab explosion from agent-opened files, (9) checkpoints that exist but aren't discoverable. Every Helios decision below is informed by one of these pain points.

---

## 2. The convention baseline — pattern-by-pattern picks

Prosumers reward **respect for their flow**, **visible state**, and **magic-with-control**. They punish focus-stealing, silent influence, and lost work. Here are Helios's picks on the thirteen conventions that matter, with explicit reasoning.

**Chat composer.** Bottom-anchored, max-width 768px, min-height 64px, auto-grow to ~280px then internal scroll. Rounded 12px (warmer than Linear's 6px, less pill-y than Claude's 20px). Attach (+) and `@` context chip region on the left-inside; model picker pill, tool toggles (plan mode, extended thinking, web, computer use), and send/stop button on the right-inside. **Send button swaps to Stop icon in place** — never move the button; server-side abort must actually kill generation (Perplexity's documented failure). Placeholder rotates between `"Describe what you want to build…"`, `"Paste a screenshot, URL, or @file…"`, `"Try /plan or @artifact"`. **Ghost text hints are the onboarding layer.**

**Slash-menu.** Inline `cmdk` popover anchored to caret, 420px wide, fuzzy-matched with keyword aliases, grouped sections (Commands · Prompts · Agents · Recent). Esc leaves literal "/". Tab autocompletes. Categories for Helios: `/plan`, `/remember`, `/forget`, `/fork`, `/diff`, `/agent`, `/detach`, `/incognito`. Never as a modal dialog.

**@ mentions.** Cursor's nested-category model wins. Top-level categories: **Files · URLs · Past chats · Artifacts · Memory · Integrations (MCP tools)**. Chips render inline, backspace-atomic, path shown on hover, subtle token-budget meter next to the chip cluster when context exceeds 60% of the window. Keep `+` orthogonal — raw file/image uploads attach above the composer as thumbnails.

**Tool-call rendering — the breakthrough Helios needs.** Default collapsed cards are the pattern, but stacking 20+ of them linearly is the "wall of cards" failure mode users complain about. **Helios's wedge: phase-grouped tool calls.** Group related calls into named phases ("Research · 5 searches", "Implementation · 12 edits", "Verification · 3 test runs"), each phase collapsed to a single row with a count, expand-all at the phase level. Errors auto-expand. Each card: icon + tool + target left; status pill (Running/Done/Failed, 18–20px) right; expand shows args top + result bottom with syntax highlight. Virtual-scroll once any result exceeds 500 lines. Add a **Chronological ↔ Grouped toggle** at the top of any run so users can flip views.

**Approval UI.** Inline cards, never modal. Three-tier permission: **Ask · Allow this session · Always allow**, with per-category granularity (file write / shell / network / MCP). Destructive actions (rm, network POST, git push) get a red left-border, cannot be "always allow"-ed without an unlock step, require explicit "Allow destructive action" click (no Enter-to-approve). Claude Code's four-option plan-approval dialog is the canonical UX: *(1) Yes, auto-accept edits · (2) Yes, manually approve edits · (3) No, refine the plan · (4) Tell Claude what to change.* Ship that verbatim. **Always-visible kill switch** in the header when an agent is running; never hide it behind a menu.

**Streaming text.** 24ms throttle (~40fps token batching), not true character-by-character (jank at high token rates). Progressive markdown; partial code blocks render with incremental syntax highlighting (Shiki, accept the small flicker — users prefer it to post-stream reveal). Pulsing caret at the stream tip. Tables deferred until the markdown pipe-block closes. Reasoning renders in a collapsed "Thought for Xs" block that **auto-opens for the first one in a session** so users discover it, then auto-collapses thereafter. "Jump to bottom" floating pill appears when scrollTop > 100px from bottom during streaming — fixes the universal "auto-scroll fights user scroll" complaint.

**Branching.** Edit-to-branch with visible `◀ 2 / 3 ▶` arrows (ChatGPT's pattern, improved). Add a **"Show tree" toggle** that opens a compact vertical dagre graph in a side panel — no shipped tool has this native, community-built BranchGPT extensions prove demand. Right-click any message: "Branch from here in new chat." Regenerate = sibling variant by default (non-destructive). **Per-turn checkpoints** (Cursor's pattern): each turn can roll back both conversation and artifact state via `⌘Shift+Z` or `/rewind` — Claude Code's four-option rewind menu is the right UX for deciding what to restore.

**History sidebar.** 280px wide, collapsible to a 56px icon rail. Time groupings: Pinned · Today · Yesterday · Last 7 days · Last 30 days · Older (virtualized). Hover reveals rename/star/delete icons; right-click for full menu. **Projects as folders** with shared instructions + knowledge (Claude Projects pattern). `⌘F` searches scoped to folder or global. `⌘Shift+O` new chat. AI-generated titles at ~50 tokens of input, rename-on-hover. **Never** default a title to the first user message (the `Warmup` collision bug Claude users complain about).

**Model selector.** Composer bottom-left pill, per-message switchable, last choice remembered per conversation. Dropdown row: name + one-line descriptor + cost tier indicator (`○◐●`). **"Auto" default for new users**, with the actually-used model labeled as a subtle badge under each response (Cursor 2.0's improvement after user complaints about "what did Auto pick?"). Benchmarks are hidden — this is a prosumer tool, not OpenRouter.

**Cost indicators.** Hidden by default for free tier. Pro tier: tiny context-window meter above composer (fills from neutral to amber as you approach 60/80/95%). BYOK / metered: per-response cost pill under each reply (e.g., `$0.02 · 1.2k in / 820 out`). **Always visible**: spend-cap setting in Settings with hard stop + graceful fallback to a cheaper model. Cursor's June 2025 pricing disaster is the lesson: never change billing semantics without visible live counters.

**Settings & shortcuts.** Single `⌘K` palette scoped app-wide with sections (Navigate · Actions · Recent Chats · Settings · Help). `?` shows a keyboard-shortcut overlay (Linear pattern; missing from Claude and a common complaint). Settings as a left-nav modal with search (Linear/Raycast lineage). Core shortcuts: `⌘Shift+O` new · `⌘K` palette · `⌘\` sidebar · `⌘.` artifact pane · `⌘Enter` send · `⌘,` settings · `⌘Shift+.` stop generating · `⌘Shift+A` agent log · `Shift+Tab` cycle permission mode.

**Empty state & onboarding.** Time-aware greeting plus four suggestion chips calibrated to Helios's artifact strengths: *"Build an interactive dashboard for…" · "Design a landing page for…" · "Analyze this CSV" · "Write an explainer with charts."* No forced tour. Contextual tooltips with dismiss-forever but accessible from Help. First artifact: subtle celebration toast with a Share CTA. First long-agent run: inline coaching ghost text inside the todo-list panel ("Helios is running a plan — you can keep chatting or close this tab; we'll notify you when it's done").

---

## 3. The Helios design system (shared across both shells)

### Typography

**Stack:** Geist Sans (UI body) · Geist Mono (code, agent logs, command ticker) · Fraunces (artifact titles, memory resurfacing moments, editorial moments). Geist is Vercel's open-source (SIL OFL), emerging as the post-Inter default for prosumer AI tools; pairing it with Fraunces differentiates without alienating. **Avoid Inter** (now generic SaaS signal), DM Sans (Google-y), Styrene (Anthropic-owned, wrong signal). **Alternatives if budget permits**: Berkeley Mono for distinctive code, Söhne + Söhne Mono for a Linear-era feel.

**Type scale (16px root):**
- UI micro `11/400/1.3` — status pills, metadata, timestamps
- UI small `12/450/1.4` — sidebar labels, secondary text
- UI default `13–14/450/1.45` — buttons, menu items, tool card titles
- Body `15–16/400/1.55` — chat messages, artifact body
- Artifact H2 `20/600/1.3/-0.01em`
- Artifact H1 `28–32/600/1.2/-0.02em`
- Display `40–56/500/1.1/-0.025em` — empty states, onboarding heroes

Negative letter-spacing at large sizes (Linear's discipline); +0.005em at 11–12px for legibility. `font-smoothing: antialiased` on macOS only — let Windows DirectWrite and Linux FreeType use defaults.

### Color

**Stance: warm dark mode + single burnt-amber accent.** This deliberately diverges from the Linear/Vercel/Cursor cool-monochrome cluster and signals "warm collaborator" instead of "cold tool." It's philosophically aligned with the Anthropic/Granola warmth trend while remaining distinctive.

**Dark (default):**
- `--bg-deep: #0F0E0D` (warm near-black, not pure #000)
- `--bg-panel: #1A1816` (sidebar, artifact chrome)
- `--bg-raised: #24211E` (modals, menus, popovers)
- `--border-subtle: #2A2724`
- `--border-strong: #3A3633`
- `--fg-primary: #F5F1EB` (warm off-white)
- `--fg-secondary: #A8A29A`
- `--fg-tertiary: #6E6963` (the "Granola gray" — reserved for AI-authored or system-generated content)
- `--accent: #E8833A` (Helios burnt amber — sun metaphor, warmer than Anthropic's `#C15F3C`)
- `--accent-weak: #E8833A33` (20% alpha, for selection fills and progress backgrounds)
- Semantic: `success #5FB580` (sage, not CTA-green) · `warning #E0B050` · `error #D96565` (muted, never screaming red)

**Light (ship day one — prosumers work in bright offices):**
- `--bg-deep: #FAF8F4` (warm paper)
- `--bg-panel: #FFFFFF`
- `--accent: #C06020` (darker for contrast on light)

**Accent discipline (critical).** The amber appears on: (1) send button fill, (2) active nav item left-border, (3) selection highlight at 20% alpha, (4) agent progress bar, (5) incoming "memory updated" chip background at 10% alpha. **Nowhere else.** This is how Linear gets away with a single `#5E6AD2` purple and still feels rich.

**Token architecture.** Emit all colors as CSS custom properties via Tailwind v4's `@theme` directive so both shells consume them identically. Use OKLCH internally for consistent perceptual steps (Linear's 2024 shift away from 98 hardcoded variables is the model). Generate light/dark from 3 inputs (base hue, accent hue, contrast ratio) so theme forks stay manageable.

### Spacing & density

**4px grid** throughout, with prosumer-sweet-spot padding. Specific values:
- **Chat message**: 12px vertical, 16px horizontal padding; line-height 1.55 on 15px body; 16px gap between same-speaker messages, 24px between speaker changes; max content width 720–760px (readable 65–72 chars)
- **Sidebar**: 32px row height (28px feels hostile to non-devs), 8px left / 12px right padding; section headers 11px uppercase, 24px tall with 8px top margin
- **Composer**: 12–14px vertical / 16px horizontal padding, min-height 44px, corner radius 12px
- **Artifact cards in chat**: 16px padding, 12px radius, 1px border at `--border-subtle`; header bar 40px with title + verb menu (Regenerate · Fork · Open)
- **Tool/phase cards**: 8px padding, 10px radius, 32px collapsed height; subagent pills 24px height with colored 2px left accent
- **Split pane gutter**: 6px, draggable (Claude's non-draggable pane is a widely-cited annoyance)

Density philosophy: **tighter than Notion, looser than Linear**. Split the difference.

### Motion

**Duration ladder:**
- 80–120ms: hover, focus, checkbox, button press
- 150–200ms: tooltip, dropdown open, menu item highlight
- 200–300ms: tool card expand, inline suggestion reveal
- 300–450ms: sidebar open/close, artifact panel slide-in
- 500–650ms: artifact-open hero moment, first-generation reveal
- >700ms: avoid unless deliberate onboarding celebration

**Easing:**
- Workhorse (80% of transitions): `cubic-bezier(0.22, 1, 0.36, 1)` — easeOutQuint
- Artifact open / large panel: `cubic-bezier(0.16, 1, 0.3, 1)` — easeOutExpo
- Elements resizing/morphing in place: `cubic-bezier(0.4, 0, 0.2, 1)` — Material standard
- Rare success overshoot (checkmarks only): `cubic-bezier(0.34, 1.56, 0.64, 1)`
- **Avoid ease-in entirely** — Linear and Vercel both explicitly prohibit it; sluggish start kills prosumer perceived speed

**Named motion recipes:**
- **Streaming**: tokens 30–50ms apart; caret pulses 1s; chunks fade-in 120ms per chunk
- **Tool card expand**: 240ms standard curve, opacity 0→1 in first 120ms, height animates after
- **Artifact slide-in from right**: 420ms easeOutExpo; chat column shrinks on same curve in parallel
- **Subagent spawn pill**: soft pulse border (accent @ 30% alpha, 1.6s loop); collapses to single-line summary with checkmark on completion
- **Memory chip fade-in**: 200ms below AI reply with small loop-back icon
- **Panel focus-steal avoidance**: artifact pane never auto-opens at full width — it opens to a 40% soft state with a "Pin open" affordance, respecting existing layout

---

## 4. The artifact surface — where Helios wins or loses

Artifacts are 80% of Helios's market value. Every competitor has gaps here; Helios must be decisively better.

**Layout.** Split view, 40–50% chat / 50–60% artifact on ≥1280px. **Gutter is drag-resizable** (fix Claude's complaint). Pane opens to a 40% soft state with a subtle toast ("New artifact · Open") rather than auto-steering — the user's current scroll and focus are preserved. **Pin open** toggle persists the pane open per-project.

**Top chrome (40px):** Browser-style tab strip for multiple artifacts in a session (capped at 6, overflow to dropdown — no shipped competitor does this). Each tab: filetype icon + truncated title + close X. Below the tab strip: **Preview / Code** segmented toggle (the universal convention) + version switcher + action cluster (Copy · Download · Publish · Remix · Detach-to-window · Share).

**Version UI.** Tab-style for the most recent 5 versions (Claude's pattern, which works at that scale). Beyond 5, a **collapsed "History" right-edge strip** in Figma style, grouped by day, with named saves floated to top. Promote any autosave to a named version with one click.

**Diff — the Helios wedge.** No shipped artifact tool has real diff. Ship **side-by-side as default for any diff >10 lines**, inline per-hunk for small changes. Accept/Reject per hunk (Cursor's pattern, which Cursor's own community forced them to keep). Language-aware syntax highlighting. For rendered artifacts (HTML/React/SVG), add a **Rendered-diff toggle** that flips between v1 and v2 visual outputs with a soft crossfade — still a category differentiator in 2026.

**Direct inline editing** (fixing Claude's biggest weakness). The artifact is a live editable surface — click into code or preview and type. Helios respects manual edits and diffs from them on next AI invocation. Surgical edits via text selection: highlight 5 lines, right-click → "Ask Helios to optimize this" → only those lines regenerate. This combines ChatGPT Canvas's inline edit + Claude's live execution + Cursor's per-selection AI.

**Element picker (v0/Bolt pattern).** In rendered preview, hover highlights DOM elements with a crosshair; click inserts `@element#footer-cta` as a context chip into the composer. Eliminates "describe the thing in prose" friction.

**File tree** (v0 pattern) for multi-file artifacts. Left rail of the artifact pane, collapsible, with new-file/rename/delete on hover.

**Error handling.** On runtime error in Preview, show an inline red-border banner with the stack trace collapsed + **"Fix with Helios"** button that prefills a message with the trace. Mirror Claude's pattern but add a **one-click "Revert to last working version"** next to it — this is the anti-loop safety competitors lack.

**Artifact gallery.** Home screen includes a Lovable-style artifact gallery (Netflix-row for "Recent artifacts" + grid for "All"), thumbnail + title + last-touched + Remix button. `@artifact` in composer opens a fuzzy picker over the gallery. **Semantic search over artifact content** ships as v1.5 (text+title+date filters at launch).

**Detach to window (desktop only).** `⌘Shift+D` opens the artifact as a separate Tauri window. Useful for dual-monitor prosumers editing code while chatting on the main screen.

**Multi-artifact within a session.** Browser-style tab strip (up to 6 visible, overflow dropdown). Prosumers have used browser tabs for 20 years; no training required. FigJam-style grid behind a "Show all" button is the secondary view.

---

## 5. The agent surface — confident, not alarming

Long-running agents are Helios's tertiary feature and the highest-risk UX. The operating principle: **show what it's doing, not that it's doing. Borrow from Claude Code's todo list, Linear's Agent Interaction Guidelines, and VS Code's Agent Sessions inbox.**

**Progress surface — the todo-list pattern.** Claude Code's live-updating markdown checklist with three states (`pending ⚪ · in-progress 🔧 · completed ✅`) is the best shipped pattern for long-running work. Helios promotes it to a **first-class right-rail panel** adjacent to chat, not hidden in a file. Each task can be clicked to expand its tool-call trace. The todo re-orders and re-writes live as the agent plans.

**Subagent rendering.** Inline colored pills embedded within todo items or chat (Claude Code's pattern). Each subagent: name + accent color + collapsed single-line result. Expand shows prompt + output. By default, **hide intermediate tokens; show only the subagent's returned summary** in the parent context (Vercel AI SDK's `toModelOutput` recommendation). **Reject tree/graph/swimlane views** — they appear in dev tools only (AutoGen Studio, CrewAI dashboards); Dibia's AI.Engineer 2025 keynote explicitly warned prosumers off topology diagrams. A vertical activity feed with collapsed colored blocks is what users actually parse.

**Plan mode.** `Shift+Tab` cycles three modes: **Normal · Plan · Auto-accept** (match Claude Code's muscle memory). Persistent status pill at the bottom-right of the composer (`⏸ plan mode on` / `⏵⏵ accept edits on`) — always visible, never hidden. Plan renders as an editable markdown artifact in the right pane with an `Approve & run` button; the four-option approval dialog ships verbatim (auto-accept / manually approve each / refine plan / reject with feedback).

**Background / ambient agents.** A Gmail-style **Agents inbox** in the left sidebar (following VS Code's Agent Sessions pattern): status dot (running · awaiting-you · done), last action snippet, relative timestamp. On completion: native OS notification (desktop) or browser push (web PWA) with **actionable buttons** (Approve · Reject · Open) where supported. Never interrupt with a modal.

**Trust signals.** Follow Linear's AIG principles verbatim: (1) **agent badge** beside any avatar where an agent acts; (2) **instant feedback** within 300ms of invoke ("Thinking…"); (3) **inspectable state** one click away (Agent Session panel); (4) **visible human owner** on every delegated artifact; (5) **disengage** — always-visible kill switch; (6) agent cannot be "accountable."

**Confidence.** Never show percentages. Show **receipts**: source citation chips under any claim (Perplexity-style numbered `[1][2]`), file chips under any edit, command chips under any shell action. Hover previews the source content.

**Cost/time ticker.** Header-bar live counter during active agent runs: `2m 14s · $0.38 · 14 steps`. Hard spend cap in settings with graceful model-downgrade fallback.

**Checkpoints.** Every agent turn creates a checkpoint. `⌘Shift+Z` opens the four-option rewind menu (restore conversation only · restore artifacts only · restore both · summarize from here). Claude Code's canonical pattern.

**Avoid:** runaway silent periods (> 30s without status update is alarming); auto-expanded tool cards that dominate chat; modal approval dialogs that steal focus while user is typing; "Thinking…" without sub-labels.

---

## 6. The memory surface — inline, auditable, scoped

Memory is where trust is won or lost. Every 2025 memory failure (ChatGPT context rot, silent-memory-update revolt, wiped memories) happened because the system acted without showing receipts. **Helios's memory stance: scoped by Project, surfaced inline with citations, editable as a simple list, never a settings-panel afterthought.**

**Scope (Claude's Projects model).** Memory is scoped to Projects, not global — prosumers understand folders. Optional "Global memory" toggle in settings is off by default. Per-session **Incognito** (ghost icon, obvious visual treatment — subtle gray border on the entire composer) bypasses both read and write.

**Recall — the Granola pattern.** Every AI reply that uses memory shows an **inline citation chip** below the reply: *"Referencing 3 items from Project memory · Mar 12 meeting · Your pricing preferences."* Click to expand the exact items used. Granola's dual-text pattern applies: user-authored content in primary foreground, AI-added/memory-pulled content in tertiary gray (`#6E6963`), with a jump-to-source hyperlink on every AI bullet.

**Write — the toast-with-undo pattern.** Whenever Helios saves a new memory: *"Saved: you prefer bullet-point summaries · Undo · Manage"* — copy ChatGPT's wording exactly, it works. Never silently update.

**Controls.** Settings → Memory shows an editable list (one memory per row, inline edit, delete button, search). Per-Project toggle to pause/reset. **No ontology, no graph by default** — Reflect/Obsidian graphs look good in demos and get ignored in daily use.

**Bi-temporal surfacing.** This is Helios's subtle differentiation. Every memory entry carries three timestamps visible on hover: **when it happened (valid time) · when it was recorded (transaction time) · when it was last updated/superseded**. For 90% of users this appears only as a hover tooltip — they don't need it. For the 10% who do (analysts replaying a decision, agents answering "what did we know when"), a dedicated **Time travel** panel (behind `⌘K → Time travel` or right-click on any memory → "Show evolution") shows the full history as a Figma-style right-rail timeline. **Reserve true bi-temporal UI for this deliberately-exposed panel only** — pushing it into primary UI would alienate mainstream users.

**Resurfacing, not notifications.** On the home screen, a subtle row: *"A week ago you were working on X · Continue?"* — Reflect's daily-note pattern, not notification-spam. Opt-out available.

**Never** show a memory graph as primary navigation. Offer a "Backlinks" list under each artifact/memory ("Referenced by 4 chats, 2 artifacts") that expands to a simple list. If a user specifically requests a graph, surface it behind an explicit "Explore" action — Raycast's progressive disclosure model.

---

## 7. Shell-specific briefs

### 7a. Tauri 2 desktop brief

**Window chrome.** Custom frameless title bar on all three platforms (`decorations: false`), platform-conditional styling. **macOS**: use Tauri 2's `titleBarStyle: "Overlay"` + `hiddenTitle: true`, inset traffic lights via `tauri-plugin-decorum` at 14×18px. **Windows 11**: full custom chrome with 46×32px caption buttons (hover red `#E81123` on close), Mica effect via `Effect::Mica` (fallback solid on Win 10). **Linux**: respect native decorations by default (GNOME/KDE users expect them), offer "Custom chrome" opt-in in settings. Tab strip integrated into title bar (Arc/Cursor pattern), 40px tall, `data-tauri-drag-region` on empty space between tabs and right controls.

**Tray + global shortcuts.** Tray icon essential for long-running agents. Left-click opens compact HUD window (`always_on_top`, auto-hide on blur); right-click shows menu (Open · New Chat · Agent: Running (3) · Pause All · Quit). macOS template images for light/dark auto-invert; dock badge via `app.set_badge_count()`; Windows taskbar overlay icon (Windows trays don't support badges). Global shortcuts via `tauri-plugin-global-shortcut`: `⌘Shift+Space` summon (never `⌘Space`, Spotlight conflict), `⌘Shift+H` quick-capture HUD. All user-remappable.

**File system & deep links.** Drag-drop: listen on `tauri://drag-drop`, pass native paths to Rust for large files. Register `.helios` file associations and `helios://` deep links (`tauri-plugin-deep-link`). Recent files in File menu + macOS Dock menu / Windows Jump List. Local MCP integrations via scoped `tauri-plugin-fs` with user-granted folder allowlists.

**Menu bar.** Unified via `tauri::menu::*`. Top-level submenus: `Helios · File · Edit · View · Artifact · Memory · Agents · Window · Help`. Custom Artifact menu (Edit · Run · Fork · Revert · Detach to Window · Copy Share Link), Memory menu (View All · Forget Selected · Import/Export), Agents menu (New Run · Pause All · Agent Log).

**Multi-window strategy — a desktop-specific differentiator.** `⌘Shift+D` detaches an artifact into its own `WebviewWindow` with label `artifact-${id}`. Floating agent monitor (`always_on_top` + `skip_taskbar`) toggled by `⌘Shift+L`. Auto picture-in-picture HUD when main window minimizes during agent runs. Persist via `tauri-plugin-window-state`. **Caution**: Windows deadlocks on sync window creation — always `async fn` commands.

**Notifications.** `tauri-plugin-notification` with actionable buttons (macOS + Windows support Approve/Reject inline on agent HITL events; Linux falls back to main app). Respect OS DND; reserve `InterruptionLevel.timeSensitive` only for "agent awaiting approval."

**Secrets.** BYOK keys via `keyring` crate (macOS Keychain, Windows Credential Manager, Linux Secret Service). Combine with `tauri-plugin-stronghold` for bulk encrypted blobs (keyring holds Stronghold's master key). **Never** use `localStorage` or plain `tauri-plugin-store` for secrets.

**Webview caveats.** WKWebView on macOS, WebView2 (Chromium) on Windows, WebKitGTK on Linux. Test on Ubuntu 22.04 LTS as Linux floor. `font-smoothing: antialiased` macOS-only. Standardize scrollbars via `scrollbar-gutter: stable` + `::-webkit-scrollbar`. Expect Linux to be 10–20% slower on heavy artifact renders — budget explicit QA time.

**Offline + updater.** Local SQLite via `tauri-plugin-sql` for session history / artifacts / memory; sync to server when online. `tauri-plugin-updater` with signed `latest.json`; non-blocking toast with "Install & Relaunch / Later"; support "Install on Quit."

### 7b. Next.js 15+ web brief

**URL structure (paste-friendly):**
- `/` marketing + unauth demo (first 3 messages free, soft wall)
- `/app` authenticated home
- `/c/[sessionId]` chat session (short prefix wins in Slack pastes)
- `/c/[sessionId]/a/[artifactId]` chat + artifact pane open
- `/a/[artifactId]?v=3&diff=2` standalone artifact, version diff
- `/m` memory dashboard · `/p/[projectId]` project
- `/share/[token]` read-only snapshot (signed, short-lived, cacheable)

Use **parallel routes** (`@artifact`) so artifact pane doesn't remount on chat nav, and **intercepting routes** so clicking an artifact opens as pane in-session but full-screen when opened cold.

**Session sharing.** Snapshot-at-share-time (Claude's model). Permission tiers: owner · editor · commenter · viewer · anonymous-read. Dynamic OG images via `opengraph-image.tsx` (`ImageResponse` from `next/og`, edge runtime, cached immutable).

**Multi-tab.** Three-layer sync: **BroadcastChannel** for auth/theme/UI coordination in-browser, **server-authoritative SSE** for mutations across devices, **Service Worker as leader** for singleton WebSocket (one tab owns the stream, others subscribe via BroadcastChannel). Never hard-lock sessions; show presence chip *"You're editing this in another tab"* instead.

**Responsive.** Breakpoints: `≥1280` 3-column studio · `1024–1279` 2-column with artifact overlay via `⌘.` · `768–1023` single column with artifact as full-screen modal · `<768` mobile with chat full-width and **artifact as Vaul bottom sheet** (snap points 50/90/100). Use `dvh` units (iOS address bar), `enterkeyhint="send"` on composer, `visualViewport` listener for keyboard.

**Auth.** Clerk primary (orgs, SSO, passkeys, SAML out-of-box); Auth.js if self-hosting. Workspace switcher top-left (Linear pattern, opens via ⌘K). Google + Microsoft + SAML for prosumer-at-work.

**BYOK on web.** Three options, default to #1: (1) **server-side KMS-backed vault**, key never leaves server — simplest threat model, trust your infra; (2) **encrypted IndexedDB** with WebCrypto PBKDF2 password-derived key — privacy-conscious option; (3) session-only in memory — safe, annoying. Offer all three; mark #2 as "Bring your own vault."

**PWA.** Installable manifest with `window-controls-overlay` for desktop Chrome installs. Workbox/`@serwist/next` for offline shell (app shell + last 20 sessions read-only). Web Push for agent completion (iOS 16.4+ supports in installed PWAs).

**Next.js 15/16 leverage.** Session routes as async RSCs streaming from server. **Partial Prerendering** for the session shell (nav/composer/artifact frame prerendered, messages stream in). Server Actions via Vercel AI SDK's `streamUI` / `createStreamableUI` so chat can stream React components inline (not just text). **Cache Components** (`use cache`) for session list + memory summary. Edge runtime for streaming LLM routes; Node for long-running background jobs.

**Onboarding.** Unauth demo: 3 free messages with preloaded prompts, soft sign-up wall. Returning: `/app` with last session restored + "Pick up where you left off" + background-agent updates banner. OAuth primary, magic link secondary.

### 7c. Design system sharing

**Structure:**
```
helios/
  packages/
    tokens/         # CSS custom properties + TS
    ui/             # shadcn-based primitives (Button, Dialog, Tabs...)
    ui-desktop/     # Tauri-specific (TitleBar, TrayHUD, AppMenu wrapper)
    ui-web/         # Web-specific (ShareDialog, OGCard, PWAPrompt)
    core/           # domain logic, API, Platform interface
  apps/
    desktop/        # Tauri 2 + Vite + React
    web/            # Next.js 15+
```

pnpm workspaces + Turborepo (Linear/Vercel/Cursor pattern). shadcn/ui as the primitive layer — copy-paste-and-own so either shell can locally diverge if truly needed without fighting a shared package. Tokens as CSS custom properties + Tailwind v4 `@theme` — works identically in both shells.

**Platform interface** for truly divergent capabilities:
```ts
interface Platform {
  notify(title, body, actions?): Promise<void>
  saveSecret(key, value): Promise<void>
  getSecret(key): Promise<string | null>
  pickFile(opts): Promise<File | string | null>
  openExternal(url): Promise<void>
  registerGlobalShortcut?(combo, handler): Promise<void>
}
```
Two implementations injected via React context at shell root: `platform-desktop.ts` (Tauri plugins) · `platform-web.ts` (web APIs + server vault proxy).

**Fork at the shell level, not at primitives.** Button/Input/Dialog/Tabs/Tooltip/Composer/ArtifactPane/MessageList are identical source across both. Only TitleBar/NavRail/AppMenu/Tray/OnboardingRoute/Share-flow differ.

---

## 8. Prioritized build order

A founding team shipping to design-conscious prosumers should sequence like this:

**P0 — the muscle-memory surface (weeks 1–8).** Chat composer, message streaming, slash menu, `@` mentions, sidebar with Projects, `⌘K` palette, model selector, settings, empty state. Single artifact pane with Preview/Code toggle and basic versioning (Claude parity). Warm-dark theme + Geist typography wired. Both shells running off shared primitives. This is "we match Claude.ai" — nothing distinctive yet, but nothing jarring.

**P1 — the artifact wedge (weeks 8–16).** Drag-resizable gutter. Multi-artifact tab strip. Side-by-side diff with per-hunk accept. Direct inline editing. Rendered-diff toggle. Element picker in preview. File tree for multi-file artifacts. "Fix with Helios" + "Revert to last working" buttons. Detach-to-window (desktop). Artifact gallery on home. **This is where Helios first visibly beats Claude.**

**P2 — the agent & memory trust surface (weeks 16–24).** Todo-list right-rail panel. Phase-grouped tool-call rendering with Chronological/Grouped toggle. Plan mode with Shift+Tab cycle + canonical 4-option approval. Permission-mode status pill. Subagent colored pills with collapsed summaries. Per-turn checkpoints + 4-option rewind. Agents inbox in sidebar. Memory scoped to Projects with inline citation chips and toast-with-undo on writes. Incognito chat with visible treatment. Cost ticker + hard spend cap. **This is where Helios earns trust competitors haven't.**

**P3 — the distinctive touches (weeks 24–32).** Bi-temporal time-travel panel behind `⌘K`. Semantic artifact search. Backlinks lists. Share-as-bounded-chat web links (Granola's viral loop). Skills marketplace. Tree-view for branch visualization. Computer-use integration with per-session permission dialog. PWA push. Claude-Code-style `/side` conversations for mid-run questions. **This is where Helios becomes itself.**

---

## 9. What to consciously avoid

Because the category is crowded and full of adoption-killing mistakes: **no Inter, no pure black backgrounds, no graph views as primary memory UI, no probability percentages ("73% confident"), no modal approval dialogs, no bouncy springs outside success moments, no focus-stealing artifact opens, no silent memory updates, no tab explosion from agent-opened files (auto-group agent-opened tabs and close on completion), no per-message billing without visible live counters, no mobile view-only for editing surfaces, no tool-call walls without grouping, no "Thinking…" without sub-labels, no radical chrome reinvention (Arc's cautionary tale — prosumers penalized it for novelty), no gradient-heavy "AI magic" chrome (signals consumer, not prosumer).**

---

## 10. The opinionated tl;dr

**Visual language.** Warm dark `#0F0E0D` with `#E8833A` burnt-amber accent; Geist Sans + Geist Mono + Fraunces; 4px grid; `cubic-bezier(0.22, 1, 0.36, 1)` as the workhorse ease; 150–300ms for micro, 400–600ms for panels.

**Primary loop.** Chat-left, draggable-gutter, multi-tab artifact pane right. Preview/Code toggle. Real side-by-side diff. Direct inline edit + surgical AI regeneration. Element picker. Per-turn checkpoints with 4-option rewind.

**Secondary loop.** Memory scoped to Projects, surfaced as inline citation chips with Granola-style gray AI-authored content and jump-to-source. Writes toast-with-undo. Bi-temporal hover tooltips; dedicated time-travel behind `⌘K`. Never a settings-panel afterthought.

**Tertiary loop.** Agents as todo-list right-rail + Shift+Tab three-mode cycle + persistent status pill + colored subagent pills with collapsed summaries + Agents-inbox sidebar. Phase-grouped tool calls, not walls of cards. Kill-switch always visible. Receipts not percentages.

**Shell deltas.** Desktop wins tray, global shortcuts, detach-to-window, system keychain, offline, actionable notifications. Web wins share URLs, multi-tab sync, PWA push, Partial Prerendering speed. Market honestly: "Desktop for long-running agents and offline work; Web for instant, shareable, zero-install."

**The market window.** Prosumer AI tooling is mature enough that muscle-memory conventions are known, and young enough that nobody has polished the artifact/agent/memory trio together. Helios's distinctiveness is the sum of fifteen small "obviously better" choices (real diff, citation chips, phase grouping, draggable gutter, multi-artifact tabs, bi-temporal hovers, warm palette, disciplined motion) rather than any one reinvention. A founding design team that ships P0–P2 with craft equivalent to Linear's has a credible shot at the Claude.ai mainstream audience's next default.
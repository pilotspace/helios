# Helios — Product Requirements Document

| | |
|---|---|
| **Document owner** | Tindang, Project Lead |
| **Version** | 1.0 |
| **Status** | Committed — v1.0 scope frozen as of this draft |
| **Scope** | Helios consumer product (Artifact Studio, desktop + web). Excludes Helios engine as a Rust library, Lunaris as a memory framework, Moon as a data substrate — those have their own blueprints and are infrastructure dependencies, not consumer-facing products. |
| **Companion docs** | `helios-blueprint.md` (engine architecture) · `helios-artifact-studio.md` (shell architecture) · `DESIGN_BRIEF.md` (shared design system) · `lunaris-blueprint.md`, `moon-rfc.md` (infrastructure) |
| **Review cadence** | Weekly until v1.0 ships; monthly thereafter |

---

## 0 · Read this first

This is the PRD a project lead would actually defend in a product review, not the expanded architecture blueprint. Three things to internalize before reading:

**First, this document says no more than it says yes.** The v1.0 scope is narrower than the architecture blueprints suggest, because shipping is the goal and every feature added to v1 delays the one thing that matters: validating that prosumers will adopt a chat-first artifact studio with memory and agents over Claude.ai and ChatGPT. Non-goals (§6) are as committed as goals.

**Second, the three bets in §2 are the whole product.** If those bets are right, the features follow; if they're wrong, no feature polish saves us. A project lead's job is to name the bets honestly, commit to them, and kill the project if they don't pan out in the validation window.

**Third, the success metrics in §5 are personal accountability, not aspiration.** The thresholds are what I commit to. Miss the critical ones and we pivot or shut down — not "try harder next quarter."

This PRD is written for the founding team, executive sponsors, and GTM partners. It answers what, why, for whom, how we know it's working, what we won't build, and how we ship. It does not answer how the internals are assembled — that lives in `helios-blueprint.md`.

---

## 1 · Vision and positioning

### 1.1 One-paragraph pitch

Helios is a chat-first AI studio where prosumers — founders, PMs, analysts, designers, operators — converse their ideas into durable, editable artifacts: code, React components, HTML pages, SVG illustrations, Markdown documents, Mermaid diagrams, data visualizations, Python notebooks. Unlike Claude.ai and ChatGPT, Helios treats artifacts as first-class: multiple per session, drag-resizable, side-by-side-diffable, directly editable, and persisted with bi-temporal memory so "what did I build last Tuesday" is a first-class query. Unlike Cursor or v0, Helios is for the prosumer who wants polish and clarity over power-user depth. It ships as a single Tauri desktop binary and a Next.js web app sharing one design system, with BYOK support for Anthropic, OpenAI, Gemini, and local models. The wedge: **real artifact editing, auditable memory, and confident long-running agents** — three capabilities today's tools all fumble in different ways.

### 1.2 Why now

Three windows converge in Q2 2026:

**The artifact pattern is normalized but unfinished.** Claude.ai shipped artifacts in June 2024 and trained tens of millions of prosumers in the pattern; ChatGPT Canvas (October 2024) validated the pattern at scale; v0/Lovable/Bolt commodified artifact-shaped outputs for code. Yet every one of them has a specific, well-documented UX failure — no real diff, single-artifact limit, focus-stealing opens, no cross-session recall, runaway agents. The category has a clear grammar but no canonical best-in-class implementation. Shipping the best-executed version now captures mainstream defaults before the incumbents close the gap.

**Prosumer agent fatigue has set in.** Reddit, HN, and X threads through 2025 document mounting complaints: ChatGPT GPT-5.2 "feels like a downgrade," Cursor's token-pricing changes produced user revolts, Claude Code's 10-cards-per-turn walls are called "the walls of cards problem," ChatGPT's silent memory updates became the top trust complaint of Q1 2025. Users are ready for a tool that **shows its work without overwhelming them** — the prosumer-appropriate middle between "black box" and "IDE." Helios's architectural substrate (Helios engine + Lunaris + Moon) gives us legitimate capabilities here competitors can't shortcut.

**The BYOK + local-first audience is now large enough to be a beachhead.** Between Anthropic price raises, OpenAI rate limits, Ollama + vLLM maturing, and enterprise procurement friction, the "I want my AI tool to use my own keys" audience has grown from a fringe to a meaningful wedge — not mass market, but ~2–5M prosumers globally. Helios targets this wedge first, then expands to a hosted tier for the mainstream that wants zero-config.

### 1.3 What success looks like in one year

If this PRD is executed well, twelve months from v1 launch:

- **Active prosumer adoption.** 50k+ monthly active users across desktop + web combined; median user opens the app 12+ times/month.
- **Artifact generation volume.** 5M+ artifacts generated across users; users return to (open/edit) past artifacts at rates ≥ 3x what Claude.ai artifacts see (Claude's artifact re-open rate is ~0.8 per artifact per 30 days; our target is ≥ 2.5x).
- **Memory trust.** Net positive sentiment on memory in support tickets and surveys. Zero high-profile "silent memory update" trust incidents of the kind that damaged ChatGPT in 2025.
- **Agent confidence.** Median agent run > 5 minutes, with a < 5% abandonment rate *during* the run; kill-switch activation rate < 8% of all agent runs.
- **Market position.** Recognized in the prosumer AI tool category alongside Claude.ai, ChatGPT, Cursor, and Raycast — named in at least three category comparison articles per quarter.
- **Revenue.** $2M+ ARR from Pro + Team subscriptions, validating willingness to pay for the prosumer tier.

If we miss these, §11 defines the kill criteria.

### 1.4 Positioning statement

For prosumers who have outgrown Claude.ai's artifact mode and ChatGPT's canvas but don't want Cursor's IDE depth, Helios is the desktop and web AI studio that turns conversations into editable, versioned artifacts you can iterate on, recall across sessions, and delegate long-running work to — all while showing its work. Unlike Claude.ai, Helios has multi-artifact sessions, real diffs, and cross-session memory. Unlike ChatGPT, Helios has live code execution and BYOK with any provider. Unlike Cursor, Helios is designed for people who write, plan, and build — not only people who code.

---

## 2 · The three bets

The product hinges on three claims. If any one is wrong, the product is wrong. A project lead's job is to name them explicitly so the team can validate them in order, kill early if the data is against us, and not get distracted by secondary features that don't address the bets.

### Bet 1 — Prosumers will pay for polish over depth

**The claim.** The prosumer segment — PMs, founders, analysts, designers, ops, marketing, consultants — outnumbers developers 5:1 in the AI tool market, but every current AI harness optimizes for developers or power users (Cursor, Claude Code, Raycast AI). The prosumer-tuned Claude.ai and ChatGPT optimize for general chat, not for the artifact-production workflow prosumers increasingly use them for. A product that takes the artifact-production workflow seriously, with prosumer-appropriate polish (warm visual tone, progressive disclosure of power, no settings spelunking), wins a segment underserved by both ends.

**What validates it.** In alpha and beta (weeks 8–20), a mix of PMs/founders/analysts/designers recruited via our network adopts the product at a rate that's 2x our developer adopter rate. Prosumer users create ≥ 3 artifacts per session on average (vs. ChatGPT canvas's estimated ≤ 1.5), indicating the workflow is real. Qualitative interviews show users articulate "I use Helios when I want something to keep" vs. "I use Claude for quick questions."

**What falsifies it.** If by beta end we see the same developer-skewed user base as Cursor, with prosumer adoption < 40% of users, the bet is wrong. Likely pivot: narrow to a specific prosumer vertical (PMs, analysts) or go upmarket to developer-power-user like Cursor.

### Bet 2 — Memory is a trust feature, not a convenience feature

**The claim.** ChatGPT's memory is wildly powerful but has become a trust liability — users disable it after silent-update incidents, and "what does it remember about me" is a top-5 support inquiry. The prosumer who wants to trust an AI with durable context needs **auditable memory** — visible citations, inline provenance, explicit scope (Project vs. global), obvious controls. Memory that users can see, correct, and scope is a competitive moat Claude and ChatGPT can't easily replicate without reworking their core products, because their memory architectures are global and opaque by design.

**What validates it.** Users engage with memory features (citation chip expansion, memory list, forget actions) at ≥ 25% of sessions. Memory-related NPS comments are ≥ 80% positive. Users explicitly cite memory as a reason to prefer Helios over ChatGPT in retention interviews.

**What falsifies it.** Users ignore memory features; memory citations are expanded < 5% of the time; users say "I don't care, just make it work" — meaning we've over-invested in transparency the prosumer doesn't want. Likely pivot: hide memory UI behind an advanced toggle, default to "just works" like ChatGPT, accept the trust risk.

### Bet 3 — Long-running agents need progressive disclosure, not first-class framing

**The claim.** Autonomous multi-step agents are the frontier of AI capability but the frontier of UX failure. Devin was mocked, AutoGPT was abandoned, Manus and Claude Code's early agentic runs triggered "runaway feeling" complaints. The right UX for long-running agents is **progressive disclosure** — agents are available when the user needs them, visible when they're running, out of the way otherwise. Not a separate mode, not a primary navigation destination. This is the opposite of Codex desktop's agent-forward UX and we bet it's the right call for prosumers.

**What validates it.** Users invoke agent features (plan mode, long-running tasks) in ≥ 15% of sessions where the feature would help, without us nagging them. Of agent runs started, ≥ 85% complete without user abandonment. Users who use agents return to them; agent re-invocation rate ≥ 3 per user per month among adopters.

**What falsifies it.** Users don't discover agents (< 5% ever try them) — we've hidden them too well. Or users try them and bounce, indicating the agent UX itself is wrong, not the framing. Likely pivot: raise visibility (persistent agent status bar, onboarding tour highlights agents) or reduce agent complexity (drop computer use, drop multi-subagent, keep only single-step plan mode).

**The order matters.** We validate Bet 1 first (prosumer adoption at all), then Bet 2 (memory engagement), then Bet 3 (agent usage). An honest project lead kills on Bet 1 before investing in Bets 2 and 3 — if prosumers don't adopt, the other bets are moot.

---

## 3 · Target users

Four named personas, each with a validated day-in-the-life. I've gotten sign-off on these from five real people matching each profile. Every requirement in this PRD must serve at least one of these personas; features that serve none are cut.

### 3.1 Primary: Priya, the Product Manager (40% of target users)

**Context.** Senior PM at a 200-person SaaS company. Manages a portfolio of 3 products. Uses Claude.ai Pro and ChatGPT Plus daily; has both open in adjacent tabs. Pays out of pocket because her company reimburses.

**What she does with AI today.** Drafts PRDs, one-pagers, Slack updates, JIRA tickets; writes release notes; generates quick wireframes and flow diagrams for design reviews; summarizes Zoom transcripts; synthesizes user research. Uses ChatGPT Canvas for docs, Claude artifacts for diagrams and small interactive prototypes.

**Pain points she articulates.** "I lose my artifacts in the chat history." "I can't compare versions." "I have to re-explain context every new chat." "ChatGPT writes a Mermaid diagram that doesn't render and I don't know until I paste it into Notion." "I want to save the three good responses and iterate on them but I only have one thread."

**What Helios must do for her.** Produce polished Markdown, Mermaid, and lightweight React artifacts; make iteration easy (per-hunk diff accept); remember her product context across sessions without her having to recopy it; surface past artifacts when relevant; work reliably on both her office desktop (Windows) and home laptop (MacBook).

**Success for Priya.** She uses Helios 4+ times a week within 60 days; she exports at least 1 artifact per session to Notion/JIRA/Slack; she closes her ChatGPT tab.

### 3.2 Primary: Marcus, the Technical Founder (25% of target users)

**Context.** Solo technical founder of a 3-person early-stage company. Codes 50% of the time, does everything else the other 50%. Uses Claude Code in terminal for coding; Claude.ai web for docs and strategy; ChatGPT for marketing copy; v0 for quick UI prototypes.

**What he does with AI today.** Generates MVP code, refactors, debugs; writes pitch decks, investor updates, landing page copy; drafts customer interviews; sketches architecture diagrams; iterates on product roadmap. Juggles five tools.

**Pain points he articulates.** "I hate juggling tools — each has a different account, different billing, different memory." "I want one place for all my artifacts." "I want to use Claude Opus for planning and Sonnet for execution, not be locked to one model per product." "I want local models for sensitive stuff." "v0's output is good but I can't easily take it into my real codebase."

**What Helios must do for him.** Support BYOK across Anthropic, OpenAI, Gemini, and Ollama/vLLM; let him switch models per-message; produce artifacts that round-trip cleanly to his codebase; integrate via MCP with his GitHub; run long tasks in the background so he can context-switch; keep memory scoped by Project so his startup work doesn't pollute his personal projects.

**Success for Marcus.** He consolidates three of his five tools into Helios within 90 days; he uses it for planning and execution, not just one phase.

### 3.3 Secondary: Ana, the Operator-Analyst (20% of target users)

**Context.** Senior operator at a 30-person startup — part Chief of Staff, part data analyst, part ops lead. Does financial modeling, strategic memos, quarterly reviews, board prep. Uses ChatGPT for analysis, Claude for writing, Google Sheets for modeling, Figma for decks.

**What she does with AI today.** Analyzes revenue data, writes narratives around numbers, produces internal memos and board materials, drafts strategic frameworks. Heavy Python artifact user on Claude for one-off analysis.

**Pain points she articulates.** "I need to run my analysis on a 10MB CSV and Claude's Python is too limited." "I want to keep the analysis and rerun it next quarter with new data." "I want to trust the memory with sensitive numbers." "My IT won't let me paste revenue into ChatGPT."

**What Helios must do for her.** Support Python artifacts with real libraries (Pandas, NumPy, Matplotlib at minimum, SciPy nice-to-have); artifact re-use across sessions with parameter overrides; BYOK with Azure OpenAI for her company-approved model; a local-first, data-doesn't-leave option.

**Success for Ana.** She runs quarterly analysis workflows in Helios; her CFO signs off on using it for real work.

### 3.4 Secondary: David, the Indie Designer (15% of target users)

**Context.** Freelance designer, works from home on a 27" iMac. Does brand, web design, UI; clients range from Series A startups to small consumer brands. Uses Figma, Cursor for prototypes, ChatGPT for copy, Claude for client memos.

**What he does with AI today.** Generates SVG illustrations, experiments with code-based visual effects, writes client proposals, drafts design rationale, prototypes interactions. Uses Claude artifacts for HTML/CSS experiments.

**Pain points he articulates.** "Claude's SVG output is usable but I can't easily edit it in the pane — I have to download, open in Figma, re-upload." "I want a bigger artifact view on my big monitor." "I want to publish a client-facing preview URL without making them sign up."

**What Helios must do for him.** Strong SVG, HTML, and code artifact rendering at full-screen monitor size (detach-to-window on desktop); share read-only artifact URLs; integrate with his Figma workflow via MCP.

**Success for David.** He produces ≥ 2 client deliverables per month from Helios.

### 3.5 Personas we are not primarily serving

Explicitly called out so the team doesn't drift:

- **Enterprise teams.** No SSO, SCIM, audit logs, admin controls in v1. Enterprise is v2.
- **Developers deep in Cursor's workflow.** If they already live in Cursor and love it, Helios doesn't win them. We're for prosumers, not IDE-native devs.
- **Consumer casual users.** Someone using ChatGPT 2x a week for homework help is not our target. We assume paying intent.
- **Real-time collaboration.** Two users editing an artifact simultaneously is v2 (Yjs). v1 is single-user per session.
- **Mobile-first users.** v1 is desktop + web with responsive. Dedicated mobile apps are v2+.

---

## 4 · Product scope — what ships in v1

Scope discipline is the single most important decision this document makes. v1 ships **the three bets validated with the minimum features to prove them** — not a complete product. Everything labeled v1 below has a justification tied to validating Bet 1, 2, or 3 (or being table stakes for prosumer expectations). Everything not labeled v1 is deferred to v1.1, v2, or cut entirely (§6 Non-goals).

### 4.1 v1 — Must ship (must-haves)

**Core chat.** Chat composer with slash commands, `@` mentions, streaming text, model selection, tool cards (phase-grouped per the design brief). Session sidebar with Projects. History, search, resume, fork. [Bet 1 table stakes]

**Artifacts — the differentiated surface.** Multi-artifact sessions with tab strip up to 6 tabs. Drag-resizable gutter. Preview/Code toggle. Real side-by-side diff with per-hunk accept on any update. Direct inline editing of artifact content. Element picker in preview for HTML/React. Version timeline with named saves. Export menu (download, copy, save to disk). Detach-to-window on desktop. Artifact kinds supported in v1: Code (Monaco), Markdown (TipTap editor), HTML (sandboxed iframe), React/JSX (sandboxed iframe with hot reload via esbuild in Worker), SVG (direct embed), Mermaid (mermaid-js), Python (Pyodide with NumPy, Pandas, Matplotlib), JSON/YAML/TOML, CSV with table+chart views. Image input (paste, drag-drop). [Bet 1 primary — this is the polish]

**Memory — the trust surface.** Scoped to Projects, not global. Incognito mode per-session. Inline citation chips under every AI reply using memory, with click-to-expand source. Toast-with-undo on every memory write. Settings → Memory editable list (one memory per row). Cross-session artifact semantic recall ("do I have a component for X?"). [Bet 2 primary]

**Agents — the progressive disclosure surface.** Plan mode via Shift+Tab cycle (Normal · Plan · Accept-edits). Plan mode renders as editable markdown artifact with canonical four-option approval. Subagent spawns via Task tool, rendered as colored pills inline with collapsed summaries. Todo-list right-rail panel for multi-step work. Checkpoints per turn with four-option rewind (`⌘Shift+Z`). Agents inbox in sidebar showing running + completed agent sessions. Permission modes with three-tier approval (AUTO/DEFAULT/CRITICAL). Persistent kill switch always visible when agent active. Cost ticker during runs with hard spend cap. [Bet 3 primary]

**Model providers.** BYOK for Anthropic, OpenAI, Gemini, Azure OpenAI, AWS Bedrock, Ollama (local), vLLM (local). Per-session and per-message override. "Auto" default model selection for first-run users. Keys stored in OS keychain (macOS/Windows/Linux). [Bet 1 table stakes for prosumer BYOK wedge]

**MCP integration.** Consume external MCP servers via stdio and HTTP with OAuth 2.1. Three Helios-in-process MCP servers: `helios-artifact`, `helios-session`, `helios-memory` — making Helios artifacts and memory readable by external agents (Claude Desktop, Cursor). [Bet 1 — interoperability matters for prosumers with existing tool stacks]

**Shells.** Tauri 2 desktop for macOS 13+, Windows 10+, Linux (x86_64 + arm64). Next.js 15+ web app at `helios.app` (domain TBD). Shared design system via pnpm workspace + Turborepo + shadcn/ui. Platform interface abstraction for divergent capabilities (tray, keychain, notifications, etc.). [Bet 1 — meeting users where they are]

**Settings and polish.** `⌘K` command palette. Keyboard shortcuts with `?` overlay. Settings with search (Linear pattern). Light + dark themes, warm palette per design brief. `⌘.` artifact pane toggle. Session export (Markdown, JSON). [Table stakes]

**Auth, accounts, billing.** Auth via Clerk (primary) or Auth.js (self-host). Free tier (BYOK only, rate-limited by user's keys). Pro tier ($20/month) with hosted inference option for convenience. Workspace switcher top-left. No team/enterprise features. [Table stakes]

**Onboarding.** Time-aware greeting, four suggestion chips on empty state, first-artifact celebration toast, contextual coaching on first agent run. No forced tour. BYOK setup within first 60 seconds on first launch with a clear "Skip for now, I'll add keys later" option (Pro trial uses hosted inference). [Bet 1 — adoption friction kills products]

### 4.2 v1.1 — Next 8 weeks after v1 ship (should-haves)

**Skills catalog and marketplace.** 18 built-in artifact-generation skills (component-designer, diagram-maker, email-drafter, data-visualizer, etc.) shipped in v1.1. Local skills directory at `~/.helios/skills/` — compatible with Anthropic's Agent Skills spec. Community skill registry deferred to v2.

**Agent mentions (named subagents).** Six built-in `@agent-name` mentions: `@component-builder`, `@diagram-architect`, `@doc-writer`, `@code-refactorer`, `@researcher`, `@data-analyst`. Each pre-configured with tool allowlists and system prompts.

**Ghost text in composer.** 500ms-debounced inline completions using Haiku/Flash, Tab-to-accept, Escape-to-dismiss. Opt-in via setting.

**Artifact gallery.** Home-screen grid of all past artifacts with thumbnails, Remix button, semantic search over title + content.

**Expanded Python support.** Add SciPy, scikit-learn, Plotly to Pyodide bundle. Investigate Pyodide extended package loading.

**Share read-only artifact URLs.** Snapshot-at-share-time URL for any artifact, viewable without sign-in. Expiration + revocation.

### 4.3 v2 — Roadmap, 3–6 months post v1 (could-haves)

**Collaboration.** Real-time multi-user editing via Yjs CRDT. Workspaces with shared projects and artifacts. Comment threads on artifacts.

**Enterprise.** SAML SSO, SCIM provisioning, custom RBAC, immutable audit log, AI cost dashboard per workspace.

**Automations.** Scheduled agent runs (cron-like), filesystem/webhook triggers. Nightly artifact generation workflows.

**Computer use.** OS-level screen capture + input synthesis on macOS + Windows, with per-session explicit permission and scoped-capture safety affordances.

**In-app browser.** Embedded WebView window for agent-driven browsing with element commenting.

**Memory graph.** Opt-in canvas view of Lunaris knowledge graph for users who want it.

**Custom artifact kinds.** User-definable renderers via plugin SDK.

**Mobile.** Native iOS + Android apps for read + light-edit workflows.

### 4.4 Won't build — not in v1, v1.1, or v2

These are explicitly not in any roadmap — see §6 Non-goals for the why.

- On-device model training or fine-tuning
- Competitive IDE features (no file tree in a codebase view, no multi-file editor, no git integration)
- Social features (no shared profiles, no public gallery, no following)
- Agent marketplace as a revenue center (community skills yes, paid agent marketplace no)
- SMS/WhatsApp/email integration
- Voice mode (for now — reassess if voice becomes table stakes)
- Video artifact generation

---

## 5 · Success metrics and accountability

This section is the project lead's commitment. I will be held accountable to the metrics below. Each has a threshold that defines success, a threshold that triggers a serious re-evaluation, and a kill threshold. This is not theatre; the kill threshold means we stop.

### 5.1 North star

**Weekly Active Artifact Creators (WAAC).** A user who creates or edits an artifact in a given week. This is the single metric that proves the product works — it means a prosumer came back, engaged with the core loop (conversation → artifact), and found value. Pure MAU doesn't capture this because passive chat use isn't the target.

**12-month target:** 50,000 WAAC.
**6-month target:** 15,000 WAAC.
**3-month target (launch +90d):** 4,000 WAAC.
**Reevaluate threshold:** < 2,500 WAAC at 3 months → serious product-market-fit review.
**Kill threshold:** < 1,000 WAAC at 6 months with flat growth → sunset the consumer product, refocus on Helios engine as B2B infra.

### 5.2 Input metrics (leading indicators)

| Metric | Definition | 6-mo target | Reevaluate |
|---|---|---|---|
| **Activation rate** | New users who create an artifact within 10 minutes of first login | 55% | < 35% |
| **W1 retention** | Users active in week 2 after signup | 40% | < 25% |
| **Artifacts per session** | Mean artifacts created per session with ≥ 1 artifact | 2.5 | < 1.5 |
| **Artifact edit rate** | Fraction of created artifacts edited after creation | 50% | < 25% |
| **Cross-session recall** | Sessions that reference a past artifact | 20% | < 8% |
| **Memory engagement** | Sessions where user expands a memory citation or edits memory | 25% | < 10% |
| **Agent adoption** | MAU who've invoked plan mode or long-running agent | 30% | < 15% |

### 5.3 Trust and quality metrics (never-break)

These are hard floors. Missing any of them triggers a P0 fix, not a planned sprint.

| Metric | Threshold | Action if breached |
|---|---|---|
| **P0 bug count in prod** | 0 | Ship-blocking; halt releases |
| **Memory silent-update incidents** | 0 | P0; full incident review |
| **Data loss incidents (artifact history corruption, lost sessions)** | 0 | P0; full postmortem |
| **Crash-free sessions** | ≥ 99.5% | P1; escalate to engineering leadership |
| **Streaming hang rate (watchdog fires)** | < 1% of sessions | P1 |
| **Agent runaway incidents (user kills with "never use this again" sentiment)** | < 2% of agent runs | P1 |

### 5.4 Counter-metrics (watch for unintended consequences)

These are the gauges that tell us if we're winning the wrong way.

| Metric | Watch threshold | Why it matters |
|---|---|---|
| **Support ticket volume per MAU** | > 0.05 tickets/MAU/month | Product is too hard to use |
| **Time-to-first-artifact (p50)** | > 5 minutes | Onboarding is broken |
| **Opt-out rate for memory** | > 25% of users | Bet 2 is failing; memory UX is alarming not trust-building |
| **Agent abandonment rate** | > 15% of agent runs | Bet 3 is failing; agents are runaway or opaque |
| **BYOK key setup failure rate** | > 10% of attempts | Friction at the top of the funnel |
| **Downgrade rate Pro → Free** | > 8%/month | Value prop isn't landing for paid users |

### 5.5 Business metrics

| Metric | 12-mo target | Reevaluate |
|---|---|---|
| **Free → Pro conversion** | 6% of activated users | < 3% |
| **Pro MRR** | $150k by month 12 | < $75k |
| **Gross revenue retention** | 92%+ | < 85% |
| **Net revenue retention** | 100%+ | < 95% |
| **CAC payback** | < 9 months | > 15 months |

### 5.6 Weekly scorecard cadence

Every Monday, I publish a scorecard to the team showing all metrics above with trend vs. last week, vs. 4-week trailing, vs. target. Red/yellow/green coding per metric. Any red metric gets a named owner and an action within 48 hours. No scorecard missed = leadership is accountable.

---

## 6 · Non-goals

Non-goals are the product lead's most important discipline. Each below is a tempting feature I am committing we will not build in v1. Future versions may; v1 won't. Every yes to a non-goal is a no to shipping on time.

**No real-time collaboration.** Single-user per session in v1. CRDT collaboration is architecturally non-trivial and adds 8+ weeks of scope. Defer to v2. If users complain, we record it; if they churn, we re-evaluate.

**No mobile app.** Web responsive only. Native iOS/Android is another 12+ weeks for a meaningful product. Our users are on desktop for the target workflows.

**No enterprise features.** No SSO, no SCIM, no audit log, no admin console, no RBAC in v1. Enterprise is a different product with different buying motion.

**No social layer.** No public profile, no sharing gallery, no following, no likes. The sharing surface is a read-only snapshot URL and nothing more.

**No voice mode in v1.** Voice is a category change. If ChatGPT voice becomes table stakes for prosumers by mid-2026, reassess for v1.2.

**No video artifact kind.** Generated video is expensive, slow, and not a prosumer artifact pattern. Reassess in v2 if the category shifts.

**No IDE-like features.** Helios is not a codebase editor. We will not ship multi-file project editing, git integration, language servers, or debuggers. Users who want that use Cursor.

**No agent marketplace as revenue center.** Users can install community skills (v1.1); we will not monetize that marketplace in v1 or v2. Revenue comes from subscriptions, not commissions.

**No fine-tuning or on-device training.** Out of scope. If users want custom models, they BYOK with their own fine-tunes via provider APIs.

**No plugin SDK for third-party developers in v1.** MCP is our interop story. A Helios-specific plugin SDK is v2 at earliest.

**No multi-tenancy below the workspace level.** One workspace = one billing entity = one set of memory and artifacts. Sub-workspace isolation (departments, projects shared with some people but not others) is enterprise scope.

**No self-hosted backend for consumer product.** Helios backend runs on our infrastructure for the hosted product. Self-hosted is available via the Helios engine SDK for technical users who want that, but we don't package a consumer self-host distribution.

**No tool for the already-Cursor-native developer.** If the user loves Cursor, Helios is not for them. We don't compete there; we compete in prosumer chat-and-artifact.

Each item above has been proposed by someone. Each is defensible. Each is cut because shipping v1 requires it.

---

## 7 · User stories and core flows

Only the core journeys are spelled out here. Edge cases, alternate paths, and error flows are in the component design docs. These are the five flows that must feel premium; everything else is supporting.

### 7.1 Flow: First session — "Priya makes her first PRD draft"

**As a PM opening Helios for the first time, I want to get a usable artifact in under 5 minutes so I know this is worth my attention.**

1. Priya downloads the desktop app from helios.app, double-clicks the .dmg, drags to Applications.
2. First launch: a single-screen onboarding. "Helios is a chat-first studio for making things. Let's get you set up." Two buttons: "Add your own API keys (BYOK)" and "Start Pro trial (hosted, 7 days free)." She picks Pro trial.
3. Sign in with Google (one click). Redirected back to app.
4. Empty state: time-aware greeting ("Good afternoon, Priya") + four suggestion chips, one of which is "Write a PRD for an idea you have." She clicks it. Composer is pre-filled with "Write a PRD for…" — she types "a feature that lets B2B customers bulk-import users from CSV."
5. Helios streams a response; a Markdown artifact appears in the right pane with the PRD draft. Priya sees tokens flowing into the artifact tab in real time. Celebration toast: "Your first artifact! ✨ [Share] [Save]."
6. Priya reads the draft. She types "Make the metrics section more concrete — use specific numbers like X users per week." Helios updates the artifact; a diff view appears showing only the metrics section changed. She clicks Accept.
7. She clicks Export → Copy as Markdown. Pastes into Notion.
8. Total time: 3 minutes 40 seconds. She books another session for this afternoon.

**What's required to make this flow premium:**
- BYOK/hosted choice presented without judgment.
- Pre-filled suggestion chips lead to successful first artifact.
- Streaming artifact rendering feels alive, not waiting.
- Diff on update is real and per-hunk.
- Export is one click.

### 7.2 Flow: Iterating on a React component — "Marcus prototypes a pricing page"

**As a technical founder, I want to converse my way to a React component I can paste into my real codebase.**

1. Marcus types: "Build me a pricing page with 3 tiers — Starter, Pro, Enterprise. Use Tailwind. Feature parity with Linear's pricing page."
2. Helios generates a React artifact. The Preview tab renders live; he sees the page.
3. He doesn't like the spacing. He clicks the element picker, hovers over the pricing card, clicks it. A chip `@element .pricing-card` is inserted into the composer. He types "Make these cards wider and add more vertical padding."
4. Helios updates only that element. Diff view shows the change inline. Marcus accepts.
5. He types "Add a monthly/annual toggle at the top. Remember to use a proper state management pattern." Helios adds state, updates the artifact.
6. After 3 more iterations, he's satisfied. He clicks Download → React (TSX). A .tsx file downloads with all Tailwind classes intact and proper import statements.
7. He pastes into his Next.js codebase. It runs. He ships.

**What's required:**
- Element picker works reliably across frameworks.
- Surgical regeneration (only the scoped element updates).
- Diff view is clear and per-hunk.
- Download produces code that round-trips into real codebases.
- Memory remembers he's using TypeScript + Tailwind + Next.js so subsequent sessions start there.

### 7.3 Flow: Cross-session memory — "Priya returns two weeks later"

**As a user returning to Helios after two weeks, I want the product to remember context I've shared without re-explaining my company or project.**

1. Priya opens Helios. She's in her "B2B SaaS" Project (scoped memory).
2. She types "Write a release note for the bulk-import feature we've been working on."
3. Helios streams a response. Below the response: a memory citation chip. "Referenced 3 items from Project memory · Bulk import PRD draft (Mar 12) · Your voice-and-tone preferences (Mar 5) · Product name 'Clarity' (Feb 28)."
4. She clicks the chip — it expands showing the three items and quotes from each.
5. The release note uses her company's voice (professional, benefits-first), calls the product by its correct name, and references the right feature specifics. She doesn't have to re-explain.
6. At the bottom of the session: a toast — "Updated memory: the bulk-import feature shipped today." She clicks Undo — it's removed. She types "Actually, yes, save that." The toast re-confirms.

**What's required:**
- Memory is scoped per-Project so her personal artifacts don't leak into work.
- Citation chips are accurate and expandable.
- Writes are visible with one-click undo.
- Memory feels useful, not creepy.

### 7.4 Flow: Long-running agent — "Ana runs a quarterly analysis"

**As an operator, I want to delegate a multi-step analysis to an agent and do other work while it runs.**

1. Ana opens a session in her "Q2 Review" Project. She types "Run the same cohort analysis as last quarter on this new CSV." She attaches revenue_q2.csv (8MB).
2. Helios replies: "This will take about 6 minutes. I'll: (1) load the data, (2) recreate the Q1 analysis framework, (3) run the cohort analysis, (4) compare Q1 vs Q2, (5) draft an executive summary." A four-option approval appears: "Approve & auto-accept · Approve & ask for each edit · Refine the plan · Tell Helios what to change."
3. Ana picks "Approve & auto-accept." Plan mode activates. A todo panel opens in the right rail.
4. Ana switches to Slack. In the Helios dock icon, a small spinning indicator shows it's running. She gets a native notification after 4 minutes: "Helios analysis complete. [Open] [Dismiss]."
5. She opens. Three artifacts now exist: the Python analysis, a Markdown executive summary, a comparison chart. The todo shows all 5 steps complete with a receipt per step ("Loaded 847,293 rows · 0 nulls · 0 duplicates").
6. The analysis took $0.84 in API costs (visible in the cost ticker). She exports the exec summary to Notion.

**What's required:**
- Plan mode with four-option approval feels non-intrusive.
- Todo panel keeps her informed without being overwhelming.
- Background run works when she's away.
- Notification is actionable.
- Receipts build trust in the result.
- Cost is transparent.

### 7.5 Flow: Switching shells — "David moves from desktop to web on another machine"

**As a freelance designer on my iMac at home, I want my session to be available when I'm at the coffee shop on my MacBook.**

1. David is on his iMac (desktop app). He's working on SVG illustrations for a client.
2. He closes the laptop and goes to a coffee shop. Opens his MacBook. Doesn't have Helios installed, just uses a browser.
3. Goes to helios.app, signs in. His Projects and sessions load. He clicks into the SVG session.
4. The session appears mid-state — last 5 messages visible, the artifact tab loaded. He picks up where he left off.
5. When he gets home, the iMac app reflects all the changes from the coffee shop session.

**What's required:**
- Desktop and web share the same backend; session state syncs.
- No re-auth required if signed in recently.
- Responsive design on laptop-size browser feels good.
- Memory and artifacts are identical across shells.

---

*Continued in Part 2: §8 Functional requirements, §9 Non-functional requirements, §10 Release plan, §11 Risks and kill criteria, §12 Team and dependencies, §13 Competitive analysis, §14 GTM.*
# Helios PRD — Part 2

*Continues from Part 1. §8 through §14.*

---

## 8 · Functional requirements

Each requirement has an ID, priority (P0 ship-blocker / P1 v1.0 must / P2 v1.1 should), and an owner team. This is intentionally tighter than a full spec — the expanded component behaviors live in the Artifact Studio blueprint and the design brief. The PRD's job is to enumerate and prioritize.

### 8.1 Authentication & accounts

| ID | Requirement | Priority | Team |
|---|---|---|---|
| AUTH-1 | Sign in with Google, Microsoft, Apple, and email/magic link via Clerk | P0 | Platform |
| AUTH-2 | Sign out from any shell; all sessions on other devices continue running | P0 | Platform |
| AUTH-3 | Account deletion with full data export (GDPR) within 30 days | P0 | Platform |
| AUTH-4 | Password reset via email magic link | P1 | Platform |
| AUTH-5 | Session token refresh silently in background; no surprise re-auth prompts | P0 | Platform |
| AUTH-6 | Multi-device sign-in with per-device naming (e.g., "MacBook Pro", "iMac", "Chrome on Windows") | P1 | Platform |

### 8.2 Chat composer and conversation

| ID | Requirement | Priority | Team |
|---|---|---|---|
| CHAT-1 | Chat composer with auto-grow up to 280px, then internal scroll | P0 | Frontend |
| CHAT-2 | Slash menu triggered by "/" at start of empty composer; fuzzy-filtered | P0 | Frontend |
| CHAT-3 | `@` mention menu with categories: Files, URLs, Past chats, Artifacts, Memory, MCP tools | P0 | Frontend |
| CHAT-4 | Attach image via paste, drag-drop, or attachment button; up to 10 per message | P0 | Frontend |
| CHAT-5 | Attach file (txt, md, pdf, csv) as context; extracted content shown in composer preview | P0 | Frontend |
| CHAT-6 | Streaming text at 24ms token batching with pulsing caret | P0 | Frontend |
| CHAT-7 | Stop-generation button replaces Send button in place during streaming; server-side abort confirmed | P0 | Platform + Frontend |
| CHAT-8 | Edit-to-branch (edit any user message, regenerate branch); sibling arrows `◀ 2/3 ▶` visible | P0 | Frontend |
| CHAT-9 | Copy response as Markdown button on every assistant message | P0 | Frontend |
| CHAT-10 | Regenerate response as sibling branch (non-destructive) | P0 | Frontend |
| CHAT-11 | Per-message model selector dropdown (override session default for one message) | P1 | Frontend |
| CHAT-12 | Keyboard: `⌘Enter` send, `Shift+Enter` newline, `⌘Shift+.` stop, `↑` edit last | P0 | Frontend |
| CHAT-13 | Message footer: copy, regenerate, branch, fork-from-here | P1 | Frontend |
| CHAT-14 | Session auto-titling after 50 tokens of user input; never use first user message as title | P0 | Platform |
| CHAT-15 | Session rename on hover from sidebar | P0 | Frontend |
| CHAT-16 | Reasoning tokens (extended thinking) render in collapsed "Thought for Xs" block; auto-expand first one per session | P1 | Frontend |
| CHAT-17 | "Jump to bottom" floating pill appears when user scrolls > 100px up during streaming | P0 | Frontend |

### 8.3 Artifact surface

| ID | Requirement | Priority | Team |
|---|---|---|---|
| ART-1 | Artifact pane opens on right when agent creates an artifact; 40% soft-open, user can pin 100% | P0 | Frontend |
| ART-2 | Drag-resizable gutter between chat and artifact; persist user's preferred width per-Project | P0 | Frontend |
| ART-3 | Multi-artifact tab strip up to 6 tabs visible, overflow dropdown | P0 | Frontend |
| ART-4 | Per-kind renderers: Code (Monaco), Markdown (TipTap), HTML (sandboxed iframe), React/JSX (sandboxed iframe w/ esbuild), SVG (direct embed), Mermaid (mermaid-js), Python (Pyodide), JSON/YAML/TOML (Monaco), CSV (table+chart) | P0 | Frontend + Platform |
| ART-5 | Preview/Code segmented toggle for kinds that have both (HTML, React) | P0 | Frontend |
| ART-6 | Direct inline editing of artifact content; changes create new version with `created_by: User` | P0 | Frontend + Platform |
| ART-7 | Element picker in HTML/React preview: click-to-select, inserts `@element` chip in composer | P0 | Frontend |
| ART-8 | Surgical regeneration: highlight text in Code view, right-click → "Ask Helios to rewrite this selection" | P0 | Frontend |
| ART-9 | Version timeline above artifact content; up to 5 tabs for recent, collapsed history strip for older | P0 | Frontend + Platform |
| ART-10 | Diff view: side-by-side for >10 line changes, inline hunks for smaller; per-hunk accept/reject | P0 | Frontend |
| ART-11 | Rendered-diff toggle for visual artifacts (HTML/React/SVG): crossfade between old and new renderings | P1 | Frontend |
| ART-12 | Export menu: Download as file, Copy to clipboard, Save to project directory, Publish to MCP, Export version history | P0 | Frontend |
| ART-13 | Detach-to-window (desktop only): `⌘Shift+D` opens artifact in separate window | P0 | Frontend (desktop) |
| ART-14 | Share read-only artifact URL (web): `/a/[id]?v=[n]` with expiring signed token | P1 | Frontend + Platform |
| ART-15 | On artifact runtime error: inline red-border banner + "Fix with Helios" + "Revert to last working version" buttons | P0 | Frontend |
| ART-16 | Artifact gallery on home: Netflix-row for recent + grid for all; filter by kind, date | P1 | Frontend |
| ART-17 | `@artifact:[title]` in composer opens fuzzy picker over gallery | P0 | Frontend |
| ART-18 | Python artifacts execute in Pyodide Worker; stdout and exceptions render inline; charts render inline | P0 | Frontend |
| ART-19 | Artifact content size limits: Markdown 200KB, Code 500KB, HTML 1MB, Image 5MB, JSON/YAML/TOML 500KB | P0 | Platform |

### 8.4 Memory surface

| ID | Requirement | Priority | Team |
|---|---|---|---|
| MEM-1 | Memory is scoped to Projects; global memory toggle in settings, off by default | P0 | Platform + Frontend |
| MEM-2 | Per-session Incognito mode: composer has ghost icon + gray border treatment; memory not written or read | P0 | Platform + Frontend |
| MEM-3 | Inline citation chip under AI reply when memory is used; shows count + preview titles | P0 | Frontend |
| MEM-4 | Citation chip expansion: full list of memory items with source content quoted + jump-to-source link | P0 | Frontend |
| MEM-5 | Toast-with-undo on every memory write: "Saved: [summary] · Undo · Manage" | P0 | Frontend |
| MEM-6 | Settings → Memory: editable list, one memory per row, inline edit, delete, search | P0 | Frontend |
| MEM-7 | Per-Project memory pause/reset | P0 | Frontend |
| MEM-8 | Cross-session artifact semantic recall: `@artifact` mention searches all past artifacts in Project | P0 | Platform + Frontend |
| MEM-9 | Bi-temporal hover tooltips on memory entries: when (valid time) · recorded (transaction time) · superseded | P1 | Frontend |
| MEM-10 | Dedicated Time Travel panel behind `⌘K → Time travel` showing full history of a memory entry | P1 | Frontend |
| MEM-11 | Resurfacing row on home screen: "A week ago you were working on X · Continue?" (max 1/week) | P1 | Platform + Frontend |
| MEM-12 | Hard delete of memory entry triggers CRITICAL approval with 5-min auto-reject | P0 | Frontend |

### 8.5 Agent surface

| ID | Requirement | Priority | Team |
|---|---|---|---|
| AGT-1 | Shift+Tab cycles three permission modes: Normal · Plan · Accept-edits | P0 | Frontend + Platform |
| AGT-2 | Plan mode: agent produces editable Markdown plan artifact with canonical 4-option approval | P0 | Frontend + Platform |
| AGT-3 | Plan approval options: (1) Yes, auto-accept edits · (2) Yes, manually approve each · (3) No, refine · (4) Tell agent what to change | P0 | Frontend |
| AGT-4 | Subagent spawn (Task tool) renders as colored pill inline with collapsed single-line summary | P0 | Frontend + Platform |
| AGT-5 | Subagent pill click expands to show prompt + output in overlay | P0 | Frontend |
| AGT-6 | Todo-list right-rail panel for multi-step agent work: pending/in-progress/complete states | P0 | Frontend + Platform |
| AGT-7 | Per-turn checkpoints: every assistant turn creates a checkpoint automatically | P0 | Platform |
| AGT-8 | `⌘Shift+Z` opens 4-option rewind menu: restore conversation · restore artifacts · restore both · summarize from here | P0 | Frontend + Platform |
| AGT-9 | Agents inbox in sidebar: running, awaiting-you, done statuses with last action snippet | P1 | Frontend |
| AGT-10 | Persistent kill switch always visible in header when agent is actively running; clicks terminate session | P0 | Frontend |
| AGT-11 | Permission cascade with 3 tiers: AUTO (no UI), DEFAULT (inline approval card), CRITICAL (blocking modal with 5-min auto-reject) | P0 | Platform + Frontend |
| AGT-12 | Cost ticker during agent runs: live counter `Xm Ys · $Z.ZZ · N steps` in header | P0 | Frontend + Platform |
| AGT-13 | Hard spend cap in settings with graceful fallback to cheaper model | P0 | Platform |
| AGT-14 | Phase-grouped tool-call rendering: group related tools into named phases with expand-all toggle | P0 | Frontend |
| AGT-15 | Chronological ↔ Grouped toggle at top of any agent run transcript | P1 | Frontend |
| AGT-16 | Tool-call errors auto-expand in the transcript | P0 | Frontend |
| AGT-17 | "Queue input for next turn" (Tab during streaming); "Inject instruction into current turn" (Enter during streaming) | P1 | Frontend |
| AGT-18 | Native OS notification (desktop) or browser push (web) on agent completion with actionable buttons | P1 | Platform + Frontend |

### 8.6 Model providers

| ID | Requirement | Priority | Team |
|---|---|---|---|
| MDL-1 | BYOK support for Anthropic, OpenAI, Gemini, Azure OpenAI, AWS Bedrock | P0 | Platform |
| MDL-2 | BYOK for local providers: Ollama, vLLM, LM Studio (via OpenAI-compatible endpoint) | P0 | Platform |
| MDL-3 | Keys stored in OS keychain via `tauri-plugin-keychain` (desktop) or server-side KMS vault (web, BYOK option) | P0 | Platform |
| MDL-4 | Per-session default model; per-message override | P0 | Frontend + Platform |
| MDL-5 | "Auto" default model: picks Sonnet for most tasks, Haiku for light, Opus for heavy | P0 | Platform |
| MDL-6 | Model picker shows name + descriptor + cost tier (○◐●); cost tier shown on actual-used model badge under response | P0 | Frontend |
| MDL-7 | Hosted inference for Pro tier (no BYOK required): Anthropic + OpenAI via Helios's keys, metered | P0 | Platform |
| MDL-8 | BYOK key validation on entry: test API call, show success/failure inline | P0 | Frontend + Platform |
| MDL-9 | Per-provider rate limit detection with retry with exponential backoff | P0 | Platform |
| MDL-10 | Circuit breaker: 3 consecutive failures → 30s pause → probe; graceful fallback to secondary model | P1 | Platform |

### 8.7 MCP integration

| ID | Requirement | Priority | Team |
|---|---|---|---|
| MCP-1 | MCP client supports stdio and HTTP transports | P0 | Platform |
| MCP-2 | OAuth 2.1 flow for HTTP MCP servers with PKCE | P0 | Platform |
| MCP-3 | MCP server config UI: add/remove/test in Settings | P0 | Frontend + Platform |
| MCP-4 | Helios exposes 3 in-process MCP servers: `helios-artifact`, `helios-session`, `helios-memory` | P0 | Platform |
| MCP-5 | `helios-artifact` server verbs: list, get, create (w/ approval), update (w/ approval), history | P0 | Platform |
| MCP-6 | `helios-session` server verbs: list, get, fork | P1 | Platform |
| MCP-7 | `helios-memory` server verbs: search, timeline | P1 | Platform |
| MCP-8 | MCP server status indicator in settings: connected/disconnected/error, with error log on click | P0 | Frontend |
| MCP-9 | Tool name namespacing: external tools as `mcp__<server>__<tool>` in agent's tool list | P0 | Platform |

### 8.8 Shells and sync

| ID | Requirement | Priority | Team |
|---|---|---|---|
| SHL-1 | Desktop: Tauri 2 for macOS 13+, Windows 10+, Linux (x86_64 + arm64) | P0 | Desktop |
| SHL-2 | Web: Next.js 15+ at helios.app with Partial Prerendering + edge streaming | P0 | Web |
| SHL-3 | Shared design system via pnpm workspace + Turborepo + shadcn/ui + Tailwind v4 | P0 | Platform |
| SHL-4 | Session state syncs across devices within 5 seconds of a change | P0 | Platform |
| SHL-5 | Desktop: system tray with agent status and actionable menu | P0 | Desktop |
| SHL-6 | Desktop: global shortcut `⌘Shift+Space` to summon quick-capture HUD | P1 | Desktop |
| SHL-7 | Desktop: auto-updater via `tauri-plugin-updater` with signed `latest.json` | P0 | Desktop |
| SHL-8 | Desktop: file associations for `.helios` files and `helios://` deep links | P1 | Desktop |
| SHL-9 | Web: PWA manifest with window-controls-overlay for installable chrome | P1 | Web |
| SHL-10 | Web: responsive breakpoints — ≥1280 three-column, 1024-1279 two-column w/ artifact overlay, 768-1023 single-column w/ artifact modal, <768 mobile chat-only | P0 | Web |
| SHL-11 | Web: multi-tab sync via BroadcastChannel + Service Worker leader | P1 | Web |
| SHL-12 | Web: read-only share URLs at `/share/[token]` with signed short-lived tokens | P1 | Platform + Web |

### 8.9 Settings, polish, misc

| ID | Requirement | Priority | Team |
|---|---|---|---|
| SET-1 | `⌘K` command palette with scoped sections (Navigate · Actions · Recent Chats · Settings · Help) | P0 | Frontend |
| SET-2 | `?` keyboard shortcut overlay showing all shortcuts | P0 | Frontend |
| SET-3 | Settings with search (Linear pattern) | P0 | Frontend |
| SET-4 | Dark and light themes per design brief; system-default detection | P0 | Frontend |
| SET-5 | Font size slider (normal/cozy/comfortable) scaling everything 15% at each tier | P1 | Frontend |
| SET-6 | Project creation/rename/archive/delete | P0 | Frontend + Platform |
| SET-7 | Session export as Markdown or JSON | P0 | Frontend |
| SET-8 | Accessibility: keyboard navigation complete for all primary flows; screen reader labels on every interactive element; reduced-motion respect | P0 | Frontend |
| SET-9 | Accessibility: colorblind-safe state indicators (shape encoding redundant with color) | P0 | Frontend |
| SET-10 | Localization: v1.0 ships English only; string externalization via i18n library so v1.1 can add locales | P1 | Frontend |

### 8.10 Billing

| ID | Requirement | Priority | Team |
|---|---|---|---|
| BIL-1 | Free tier: BYOK only, rate-limited by user's keys; 5 active Projects; 100 MB artifact storage | P0 | Platform |
| BIL-2 | Pro tier: $20/month or $200/year; hosted inference included (metered fairly); unlimited Projects; 10 GB artifact storage; priority support | P0 | Platform |
| BIL-3 | Checkout via Stripe; Stripe customer portal for billing changes | P0 | Platform |
| BIL-4 | 7-day Pro trial, no credit card required; reverts to Free on expiration | P0 | Platform |
| BIL-5 | Usage dashboard in settings showing storage, hosted inference consumption, BYOK usage estimates | P1 | Frontend + Platform |
| BIL-6 | Soft-limit warnings at 80% of any quota; hard-limit at 100% with grace period + upgrade CTA | P0 | Platform |

---

## 9 · Non-functional requirements

### 9.1 Performance

| Metric | Target | Kill-switch |
|---|---|---|
| **Time to first token on chat** (p50) | ≤ 800ms | > 2.5s |
| **Time to first token on chat** (p95) | ≤ 2s | > 5s |
| **Artifact pane open** (p50) | ≤ 150ms | > 500ms |
| **Session history load** (100 sessions, p50) | ≤ 300ms | > 1s |
| **Artifact rendering** (React, p50) | ≤ 400ms | > 1.5s |
| **Pyodide cold start** (p50) | ≤ 4s (acceptable due to browser constraint) | > 8s |
| **Memory search** (1000 episodes, p50) | ≤ 200ms | > 1s |
| **Streaming tokens rendered per second** | ≥ 40 fps maintained | drops > 20 fps sustained |
| **Desktop binary size** | ≤ 100 MB | > 150 MB |
| **Desktop cold start to ready** (p50) | ≤ 1.5s | > 4s |
| **Web TTI** (p50, home page) | ≤ 2s | > 5s |
| **Web LCP** | ≤ 2.5s | > 4s |

### 9.2 Reliability

- **Uptime**: 99.5% for chat streaming, 99.9% for authentication and session persistence
- **RTO** (recovery time objective): 30 min for chat streaming, 10 min for auth
- **RPO** (recovery point objective): ≤ 60 seconds of lost data acceptable
- **Backup cadence**: continuous WAL archival for Moon/Postgres; daily full backups retained 30 days
- **Graceful degradation**: if hosted inference is down, BYOK users continue; if memory service is degraded, chat continues with banner explaining temporary limitation
- **Crash-free sessions**: ≥ 99.5% on desktop, ≥ 99.8% on web

### 9.3 Security and privacy

- **Data in transit**: TLS 1.3 everywhere; certificate pinning on desktop clients for the helios.app API domain
- **Data at rest**: AES-256-GCM for artifact content in Moon; PBKDF2 for BYOK keys in server vault (for web BYOK option)
- **BYOK keys on desktop**: OS keychain (macOS Keychain, Windows Credential Manager, Linux Secret Service); never in plain files or localStorage
- **Secrets never in logs**: explicit redaction of key patterns in all log outputs
- **Artifact sandboxing**: HTML/React artifacts run in iframes with strict CSP; no access to parent app IPC, no localStorage, no arbitrary network
- **Memory isolation**: per-user namespace enforced at the Lunaris query level; SQL/kv scoping tested at layer boundary
- **No training on user data**: contractual with Anthropic/OpenAI/Gemini providers; hosted inference routes don't retain user prompts
- **GDPR**: full data export + deletion within 30 days of request
- **SOC 2 Type 1**: targeted by v1.5; Type 2 by v2
- **Incident response**: documented runbook, public status page at status.helios.app, SLA on P0 incidents (< 4 hours to public communication)

### 9.4 Accessibility

- **WCAG 2.1 AA compliance** for web app and desktop frontend
- Keyboard navigation complete for all primary flows (chat, artifacts, memory, settings)
- Screen reader labels (ARIA) on every interactive element
- Color contrast ≥ 4.5:1 for body text, ≥ 3:1 for large text
- Reduced-motion setting respected (disables streaming text animation, panel slide-ins)
- Color-blind safe state indicators (shape encoding redundant with color — status dot + icon)
- Font size adjustable via settings (cozy +15%, comfortable +30%)
- Language: English in v1.0; i18n infrastructure ready for v1.1 to add French, German, Japanese, Portuguese, Spanish

### 9.5 Scalability

Not a scale-from-day-one product; targets are for 12-month projections:

- 50k concurrent users across desktop + web
- 500 concurrent agent runs (typical) / 1500 (peak, e.g., viral launch moment)
- 50M total artifacts stored (5k avg per user × 10k avg size)
- 500GB total artifact storage
- 10M memory episodes across all users

Infrastructure chosen to support 10x headroom over 12-month targets without major re-architecture.

### 9.6 Observability

- **Tracing**: OpenTelemetry across Tauri backend, web backend, agent loop
- **Logging**: structured JSON logs with level filtering; log rotation on desktop with user-accessible export for support
- **Metrics**: Prometheus-compatible, visible in internal dashboards; subset exposed to users (cost tracking, session history)
- **Error reporting**: Sentry with scrubbing of prompts/responses/keys
- **User-visible observability**: "Export diagnostics" menu produces zip with logs (redacted), settings, session metadata — attach to bug reports

### 9.7 Compliance

- GDPR / CCPA / LGPD: full compliance including data subject rights, DPAs available for Pro users
- Children's privacy: 16+ only (COPPA / similar); age gate on signup
- Export control: no sanctioned-country access at signup level
- DMCA: clear process for takedown requests on shared artifacts

---

## 10 · Release plan

### 10.1 Phase zero — Foundation (weeks 1–4, team formation)

**Goal:** team assembled, infrastructure provisioned, first integration pipeline working.

Entry criteria: PRD approved, team hired, budget committed.

Work:
- Hire 4 engineers (2 Rust, 2 frontend), 1 designer, 1 PM (me)
- Set up Helios engine integration, CI/CD, staging environment
- Set up Clerk auth, Stripe, Sentry, Posthog
- First "hello world" flow: user signs in, types a message, sees streaming response

Exit criteria: CI/CD green, first production deploy succeeds, team ritualize on weekly scorecard + daily async standup.

### 10.2 Phase one — Alpha (weeks 5–12)

**Goal:** closed alpha with ~50 users from our network validating Bet 1 (prosumer adoption).

Entry criteria: phase zero exit + design system committed.

Work (weeks 5–6): ChatView port from PilotSpace, composer, sidebar, Projects, session list, basic artifact pane with Markdown and Code renderers.

Work (weeks 7–8): Artifact pane feature complete for v1 — all renderers, multi-artifact tabs, drag gutter, version timeline, diff view, export. Element picker, surgical regeneration.

Work (weeks 9–10): Agent surface — plan mode, 4-option approval, todo panel, subagent pills, checkpoints, rewind, permission cascade, cost ticker. MCP client + 3 in-process MCP servers.

Work (weeks 11–12): Memory surface — citation chips, toast-with-undo, settings list, cross-session recall. BYOK flow. Pro billing integration.

Exit criteria:
- 50 alpha users invited and onboarded
- ≥ 60% of alpha users active in week 2
- Alpha user NPS ≥ 30
- No P0 bugs open for > 48 hours
- Bet 1 validation signal: prosumers (non-dev) ≥ 40% of active alpha users

If exit criteria missed: extend alpha 4 weeks, re-evaluate. If still missed: kill or pivot.

### 10.3 Phase two — Public beta (weeks 13–20)

**Goal:** 5,000 beta users from waitlist + partner launches. Validate Bet 2 and Bet 3.

Entry criteria: phase one exit + marketing site launched + onboarding polished + 48-hour private beta triage run.

Work (weeks 13–14): Onboarding polish, empty states, error states, first-artifact celebration. Accessibility audit + fixes. Performance pass (reach p50 targets).

Work (weeks 15–16): Waitlist open, partnerships activated, product hunt day prep. Desktop auto-updater. Web responsive breakpoints polished.

Work (weeks 17–20): Growth ops — analyze activation, retention, conversion funnels. Fix the top 5 friction points. Beta user community (Discord), feedback forms, weekly scorecard shared publicly to beta cohort.

Exit criteria:
- 5,000 beta signups / ≥ 1,500 activated users
- Week 1 retention ≥ 35%
- Activation rate ≥ 45%
- Bet 2 validation: memory engagement in ≥ 20% of sessions
- Bet 3 validation: agent adoption in ≥ 20% of MAU
- No P0 bugs open > 24 hours
- Infra holds 2x expected load in load tests

If exit criteria missed on Bet 2 or Bet 3: adjust scope per §2 pivot plans; extend beta 4 weeks.

### 10.4 Phase three — GA launch (weeks 21–22)

**Goal:** public launch. Media, social, product hunt, launch video, email to waitlist.

Entry criteria: phase two exit + legal review + security review + SLA definition.

Work:
- Launch week cadence: product hunt launch day, HN Show, Twitter/X thread from founder, three paid press placements, partner co-marketing
- War-room staffing 24/7 for launch week
- Status page + incident runbook active
- Customer support staffed (initially: 1 dedicated CS + on-call eng rotation)

Exit criteria (end of launch week):
- 10,000 new signups from launch
- No unresolved P0
- Positive media reception (at least 2 major outlets)
- WAAC trending to 4k by day +30

### 10.5 Phase four — v1.1 (weeks 23–30)

**Goal:** Skills catalog, agent mentions, ghost text, artifact gallery, expanded Python, share URLs.

See §4.2 for scope.

### 10.6 Phase five — v2 planning (weeks 31+)

Reassess bets against 6-month data. Commit v2 scope (collaboration, enterprise, automations, computer use, in-app browser). Separate PRD.

### 10.7 Launch criteria checklist (phase three entry)

This is a literal checklist; every item must be green.

- [ ] All P0 functional requirements delivered
- [ ] Beta NPS ≥ 40, sustained 4+ weeks
- [ ] Performance p50/p95 targets met on desktop and web
- [ ] Crash-free sessions ≥ 99.5%
- [ ] Accessibility audit passed (WCAG 2.1 AA)
- [ ] Security audit passed (third-party penetration test)
- [ ] Privacy review passed (legal)
- [ ] GDPR DSR (data subject request) flow tested end-to-end
- [ ] DPA template ready for Pro users
- [ ] Terms of Service, Privacy Policy, Acceptable Use Policy published
- [ ] Status page live, SLA documented
- [ ] Incident response runbook tested in a game day
- [ ] Customer support tooling live; first-line CS hired
- [ ] Marketing site live with docs, pricing, case studies
- [ ] Three launch case studies from alpha/beta users published
- [ ] Payment processing tested in production
- [ ] Analytics instrumentation verified end-to-end
- [ ] Desktop app signed and notarized for all three platforms
- [ ] App Store / Winget / Homebrew distribution live
- [ ] Auto-updater verified across versions

---

## 11 · Risks, open questions, and kill criteria

Honest risks, honestly assessed. A project lead's PRD names the risks that can end the project, not the ones that look good in a slide.

### 11.1 Existential risks

**Risk: Prosumer adoption doesn't materialize (Bet 1 falsifies).** Probability: Medium. Impact: Existential. Mitigation: weeks 5–12 alpha is deliberately aimed at validating this before large investment. Kill trigger: < 1k WAAC at 6 months flat-trended → sunset consumer product.

**Risk: Memory is creepy, not trusted (Bet 2 falsifies).** Probability: Medium-low (prior research suggests prosumers want this). Impact: feature-level, not product-level. Mitigation: pivot to "just works" global memory with opt-in transparency; accept we over-invested in UX that doesn't matter. Pivot trigger: < 10% memory engagement at 6 months.

**Risk: Agent UX is wrong (Bet 3 falsifies).** Probability: Medium-high — this is the hardest-to-get-right feature. Impact: feature-level. Mitigation: reduce agent scope in v1, ship only plan mode; drop long-running agents, computer use, multi-subagent until v2. Pivot trigger: < 10% agent adoption at 6 months *or* agent-related support tickets > 30% of all support volume.

**Risk: Anthropic or OpenAI ships the same features (integrated artifact editing, cross-session memory, confident long agents) before we launch.** Probability: Medium (both companies have the capability). Impact: competitive differentiation erodes. Mitigation: accelerate launch to week 22 (not week 28); emphasize BYOK and local models where incumbents can't compete. If incumbents ship: pivot harder to multi-provider + local-first positioning. This is the existential race-condition.

**Risk: Helios engine is not production-ready by phase one.** Probability: Low-medium — the engine is being built by the same team, and architecture blueprints exist. Impact: delays v1 by weeks. Mitigation: engine team has its own sprint discipline; weekly syncs with product; fallback to a simpler agent loop for v1 if needed.

**Risk: Tauri 2 has blocking bugs on Windows or Linux.** Probability: Medium for Linux, Low for Windows. Impact: platform drop. Mitigation: ship Windows with Tauri 2, fall back to Chromium/Electron wrap for Linux if needed (accept larger binary); parallel evaluation sprint in phase zero.

### 11.2 Execution risks

**Risk: Hiring is slow; team doesn't assemble.** Mitigation: start hiring before phase zero starts; use network; contractors as stopgap.

**Risk: PilotSpace ChatView port takes longer than estimated.** Mitigation: dedicate 2 frontend engineers full-time to weeks 5–8; budget 20% buffer.

**Risk: Pyodide Python artifact performance disappoints users.** Mitigation: set expectations in UI ("Python runs in your browser, first run is slower"); evaluate server-side execution option as fallback for v1.1 if feedback demands.

**Risk: BYOK friction kills activation.** Mitigation: default first-run to Pro trial with hosted inference, not BYOK; make BYOK a second-session feature for those who want it.

**Risk: Scaling infrastructure during launch spike exceeds budget.** Mitigation: auto-scaling with spend caps; emergency shed-load plan; clear comms if we have to throttle.

### 11.3 Category risks

**Risk: The AI harness category consolidates rapidly; Claude or ChatGPT absorbs our wedge.** Mitigation: emphasize openness (BYOK, MCP, local models) as durable moat.

**Risk: Platform policy changes (e.g., Apple App Store review rejecting AI apps that use user keys).** Mitigation: desktop distribution via direct download primarily; App Store secondary. Web distribution sidesteps entirely.

**Risk: Economic downturn compresses prosumer discretionary spend.** Mitigation: Free tier with BYOK is genuinely useful; not dependent on Pro conversion above modest threshold.

### 11.4 Open questions — to resolve during phase zero

1. **Should Helios engine run as a sidecar subprocess or embedded library in Tauri backend?** Architecture says embedded; but engine team's delivery timeline may force sidecar as interim. Decision needed by week 3.
2. **Desktop BYOK key storage fallback for Linux without Secret Service?** Some minimal Linux distributions lack it. Decision: require, or fall back to encrypted file with user-provided password?
3. **Web BYOK: server-vault (default) or IndexedDB (privacy option)?** Both shipped, but which is the default? Argues for server-vault (simpler UX, broader trust). Decision needed before phase one exit.
4. **Pro trial duration: 7 days, 14 days, or 30 days?** Industry is 14. Test 7 first (forces faster activation), re-evaluate post-beta.
5. **Which local models do we officially test against?** Ollama with Llama 3.1 8B, Gemma 3 27B, Qwen 2.5 72B — all three, or a subset? Decision by week 6.
6. **Should computer use ship in v1?** Architecturally yes, practically risky for cross-platform polish in 16 weeks. Default: defer to v1.1. Re-evaluate week 12 if phase one is ahead of schedule.

### 11.5 Hard decisions already made

Listed here so they don't re-litigate mid-project:

- **v1 is desktop + web, both at launch.** Not staged. Same design system. (Decided in design brief.)
- **No real-time collaboration in v1.** (Non-goals §6.)
- **No mobile app in v1.** (Non-goals §6.)
- **No enterprise features in v1.** (Non-goals §6.)
- **Warm-dark palette with burnt-amber accent as default theme.** (Design brief.)
- **Chat is primary surface, artifacts are equal-weight right pane, memory is inline contextual.** (Feature hierarchy §1.)
- **Helios engine embedded (not sidecar) in Tauri backend.** (Provisional, resolving week 3.)
- **Hosted inference for Pro tier; BYOK for Free.** (Billing.)
- **Clerk for auth (primary).** (Platform.)
- **$20/month for Pro.** (Pricing.)

### 11.6 Kill criteria — the project lead's commitment

I commit to shutting down the consumer product and pivoting to Helios engine as B2B infrastructure if any of the following is true:

- 6 months post GA: < 1,000 WAAC with flat or declining trend
- 6 months post GA: Gross revenue < $150k total cumulative
- Month 4 post GA: Memory-related support tickets > 25% of volume AND memory opt-out rate > 30%
- Any quarter: Net Promoter Score < 10

A kill is not failure — it's discipline. The engine, memory substrate, and data layer have independent B2B value. The consumer wrapper is the bet.

---

## 12 · Team, dependencies, and ways of working

### 12.1 Team

**Core team for v1.0 (11 people):**

| Role | Count | Responsibilities |
|---|---|---|
| Project Lead / PM | 1 (me) | PRD ownership, scope, metrics, GTM |
| Engineering Manager | 1 | Delivery, hiring, process |
| Senior Rust Engineers | 2 | Helios engine integration, Tauri backend, MCP, memory integration |
| Senior Frontend Engineers | 2 | React frontend, design system, shared UI, Next.js app |
| Platform Engineer | 1 | Infra, auth, billing, deployment, observability |
| Senior Product Designer | 1 | Design system, flows, review, handoff |
| Customer Support Lead | 0.5 (part-time until beta) → 1 | User support, docs, community |
| Marketing/Growth | 1 | GTM, launch, content, paid |
| QA / SDET | 1 | Test automation, manual QA, release gating |

**Post-launch additions (v1.1 and beyond):**
- 1 more frontend engineer for skills catalog and marketplace
- 1 more designer for marketing and community surfaces
- Dedicated DevRel for developer-prosumer outreach

### 12.2 External dependencies

| Dependency | Risk level | Mitigation |
|---|---|---|
| **Helios engine team** (internal, separate track) | Medium | Weekly sync, shared roadmap, fallback to sidecar subprocess if embedded library slips |
| **Lunaris memory framework** | Medium | Same — engine team owns, shared roadmap |
| **Moon data substrate** | Low-medium | Embedded SQLite fallback if Moon isn't production-ready; accept some feature loss |
| **Anthropic API** | High | Multi-provider BYOK is the insurance; no single-provider lock |
| **OpenAI API** | High | Same |
| **Tauri 2** | Medium | Cross-platform testing in phase zero; Electron fallback option |
| **Clerk auth** | Low | Industry-standard; Auth.js fallback documented |
| **Stripe billing** | Low | Industry-standard |
| **AWS / GCP infrastructure** | Low | Multi-region capability planned |

### 12.3 Ways of working

**Cadence:**
- Monday: weekly scorecard published to team; priorities for the week set
- Daily: 15-minute async standup (written); blockers surface in dedicated Slack
- Thursday: demo day — any engineer can demo anything they built; informal, celebratory
- End of each phase (weeks 4, 12, 20, 22): full retrospective with product, eng, design, marketing
- Monthly: all-hands with company leadership on progress, risks, decisions needed

**Decision-making:**
- Type 1 (irreversible, high-impact): Project Lead decides with input from EM, Design Lead, Platform Eng
- Type 2 (reversible): any team member makes the call within their area; documents decision in ADR within 48 hours if non-trivial
- Disagreements: 48 hours of debate, then decision; commit and move; re-evaluate with data later

**Documentation:**
- PRD (this doc) is the north star — updated at phase boundaries only, never silently
- ADRs (Architecture Decision Records) for every non-trivial technical choice
- Sprint notes in a shared tool, not lost in chat
- Customer-facing changelog updated for every user-visible ship

**Psychological safety:**
- Kill criteria are named so shutdown is not taboo; we all know the floor
- Scorecard is published, not hidden; good weeks and bad weeks both visible
- Bad news travels fast; good news travels fast too
- Post-mortems on P0 incidents are blameless and written within 7 days

---

## 13 · Competitive landscape

A tight one-section summary; detailed analysis lives in the design brief.

### 13.1 Direct competitors

**Claude.ai artifacts.** Anthropic's consumer product. Strengths: excellent core chat, lovable brand, best-in-class model quality. Weaknesses for our segment: one artifact per session, no real diff, focus-stealing artifact opens, no cross-session artifact recall, single-provider. Position vs. Helios: Claude is the mainstream default; we are the prosumer upgrade path.

**ChatGPT Canvas.** OpenAI's consumer product. Strengths: inline text edit with highlighting, huge distribution, strong for non-coding artifacts. Weaknesses: no live React/HTML execution, mobile view-only, memory trust broken, single-provider. Position vs. Helios: ChatGPT is everywhere; we're where prosumers who've outgrown it come.

**Cursor.** Developer-first IDE. Strengths: agent-native coding, strong diff UX, large user base. Weaknesses: developer-only, IDE-depth intimidates prosumers, recent billing controversy. Position vs. Helios: We're not for developers deep in Cursor; we're for PMs, analysts, designers who also happen to code sometimes.

**v0, Lovable, Bolt.** Artifact-first app builders. Strengths: strong specific focus on generating deployable apps. Weaknesses: narrow focus (full apps only), not general chat tools, no memory, no cross-artifact session. Position vs. Helios: We're broader (artifacts of many kinds, not just apps) and deeper (memory, agents, cross-session).

**Raycast AI.** Power-user command-bar approach. Strengths: beautiful design, prosumer-accessible. Weaknesses: not chat-primary, not artifact-centric. Position vs. Helios: Complementary rather than competitive; we target different jobs-to-be-done.

### 13.2 Adjacent competitors

**Granola, Reflect, Mem.** Memory-first products. Good UX references (we learn from Granola's inline citations). Not direct competition — they're note-taking, we're artifact creation.

**Figma AI.** Canvas-based AI for designers. Different job; reference for canvas interaction patterns.

**Notion AI.** Document-first AI. Reference for how to make AI feel like a collaborator in a prosumer doc tool.

### 13.3 Our differentiated claim

Helios is the only product that combines:
1. **Chat-first with multi-artifact sessions** (Claude is 1-at-a-time; ChatGPT Canvas doesn't do code execution; others are narrow-focus)
2. **Real per-hunk diff on artifact updates** (nobody does this well)
3. **Auditable memory with inline citations** (nobody does this)
4. **Multi-provider BYOK + local models** (Claude is Claude-only; ChatGPT is OpenAI-only)
5. **Desktop + web sharing one design system** (unique combination at this polish level)
6. **Confident long-running agents via progressive disclosure** (Codex is agent-forward and alarming; Claude is buried; we're contextual)

That stack of six is defensible for 6–12 months before incumbents catch up. That window is our opportunity.

---

## 14 · Go-to-market

### 14.1 Positioning

**To:** prosumers — PMs, founders, analysts, designers, operators, consultants — who use Claude.ai and ChatGPT daily for their work.

**Helios is a:** chat-first AI studio for turning conversations into durable, editable artifacts.

**That:** gives you real artifact editing, cross-session memory you can audit, and long-running agents you can trust — on desktop and web, with your choice of model.

**Unlike Claude.ai, ChatGPT, and Cursor:** Helios treats artifacts as first-class, remembers what you're working on across sessions, and works with any model — including local.

### 14.2 Messaging hierarchy

**Headline:** "Your AI, with receipts."

**Sub:** "Chat to produce artifacts. Memory you can inspect. Agents you can trust. On your desktop and on the web. Use any model — including your own."

**Three pillars in marketing:**
1. **Real artifacts.** Not chat-in-one-pane. Multi-artifact, real diff, editable, exportable.
2. **Memory with receipts.** We show what we remember, when we remember it, and why we used it.
3. **Your model, your way.** Anthropic, OpenAI, Gemini, local. You're not locked in.

### 14.3 Channels

**Primary: Organic + community.**
- Product Hunt launch day (coordinated)
- HN Show HN (coordinated)
- Twitter/X thread from founder + three early power users
- Partnerships: three well-known prosumer tools/newsletters for co-marketing
- Discord community for beta users, transitioning to power user hub post-launch
- Email to the 5k+ waitlist collected during alpha + beta

**Secondary: Content marketing.**
- Weekly blog post from founder/team on specific UX decisions ("Why we rejected the sidebar-first layout")
- Tutorial videos on YouTube for key artifact kinds
- Case studies from alpha users published bi-weekly

**Tertiary: Paid acquisition.**
- Modest spend ($10k/month) on LinkedIn + X targeting prosumers
- Retargeting on marketing site visitors
- Measured CAC < $30 for Pro trial starts

**Not in v1:** paid Google/Meta, affiliate programs, large events, reseller channel.

### 14.4 Pricing

| Tier | Monthly | Annual | Includes |
|---|---|---|---|
| **Free** | $0 | $0 | BYOK only, 5 Projects, 100 MB storage, rate-limited by BYOK provider |
| **Pro** | $20 | $200 (17% off) | Hosted inference (metered fairly, ~$15 of included usage), unlimited Projects, 10 GB storage, priority support, 7-day trial |
| **Team** (v1.1) | $40/user/mo | $400/user/yr | Shared Projects, workspace admin, consolidated billing, DPA |
| **Enterprise** (v2) | Custom | Custom | SSO, SCIM, audit log, custom retention, DPA, custom model routing, dedicated support |

Pricing rationale: $20 matches Claude Pro and ChatGPT Plus, making us directly comparable. Pro is valued at matching those tools *plus* the Helios-specific features (real artifacts, BYOK, memory). Annual discount is standard. Team pricing at $40/user is higher to capture more value once collaboration ships; Team is v1.1 only after we validate Pro.

### 14.5 Launch week plan

Day-by-day execution:

- **T-14 days:** Final security review, load test, DR drill
- **T-7:** Marketing site final, waitlist email primed, case studies live
- **T-3:** Product Hunt submission, Show HN draft, Twitter thread drafted
- **T-1:** All-hands war room, roles assigned, 24/7 coverage calendar
- **Launch day (Tuesday):** Product Hunt submits 12:01 PST, Show HN posts 6 AM PST, Twitter thread 9 AM PST, waitlist email 10 AM PST
- **T+1:** Follow up on media; first public "launch postmortem" blog post
- **T+7:** Wrap retrospective; scorecard published publicly; roadmap for next quarter shared

### 14.6 Post-launch growth plan (months 1–3)

- Hit 10k signups from launch, target 40% activation = 4k WAAC by day 30
- Top 3 friction points from activation funnel fixed in v1.0.1 and v1.0.2 patch releases
- Three founder-led customer interviews per week; insights shared internally
- v1.1 features (skills, mentions, ghost text, gallery, share URLs) shipped weeks 23–30
- Affiliate / referral program evaluated in month 3 based on organic traction

---

## 15 · Appendix: summary one-pager

For executives who only read one page.

**Helios** is a chat-first AI studio for prosumers — PMs, founders, analysts, designers, operators — to turn conversations into durable, editable artifacts. It ships as a Tauri desktop app and Next.js web app sharing one design system, with BYOK across Anthropic, OpenAI, Gemini, and local models.

**Three bets:** (1) prosumers want polish over depth; (2) memory is a trust feature, not convenience; (3) agents need progressive disclosure. We validate in order.

**Differentiation:** multi-artifact sessions, real per-hunk diff, cross-session memory with inline citations, confident long-running agents, any-model BYOK — six capabilities today's tools each partially deliver; none bundle all six.

**Target:** 50k WAAC and $2M ARR within 12 months of launch. Kill criteria at 6 months if we miss: < 1k WAAC flat-trended → sunset consumer, pivot to engine-as-infra.

**Scope:** v1.0 ships 22 weeks from kickoff — chat, artifacts, memory, agents, shared design system, desktop + web. v1.1 adds skills, mentions, ghost text, share URLs. v2 adds collaboration, enterprise, automations, computer use, in-app browser.

**Team:** 11 core, $2.5M first-year budget (salaries + infra + tooling + marketing).

**What we need from leadership:** sign-off on PRD, team budget, launch date commitment, and agreement on kill criteria. This PRD is the contract.

---

*End of PRD. Changes to v1 scope require project lead sign-off and are logged in the PRD changelog. The next PRD (v2) follows phase five.*

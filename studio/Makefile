# Helios Studio — build, test, and release commands
# Usage: make <target> from the studio/ directory

SHELL := /bin/bash
.DEFAULT_GOAL := help

# Directories
UI_DIR    := src-ui
TAURI_DIR := src-tauri
ROOT_DIR  := $(shell pwd)

# Colors
CYAN  := \033[36m
GREEN := \033[32m
YELLOW := \033[33m
RESET := \033[0m

# ─── Help ───────────────────────────────────────────────────────────────────

.PHONY: help
help: ## Show this help
	@echo ""
	@echo "$(CYAN)Helios Studio$(RESET) — Makefile targets"
	@echo ""
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | \
		awk 'BEGIN {FS = ":.*?## "}; {printf "  $(GREEN)%-20s$(RESET) %s\n", $$1, $$2}'
	@echo ""

# ─── Setup ──────────────────────────────────────────────────────────────────

.PHONY: setup
setup: ## Install all dependencies (pnpm + cargo)
	cd $(UI_DIR) && pnpm install
	cd $(TAURI_DIR) && cargo check

# ─── Development ────────────────────────────────────────────────────────────

.PHONY: dev
dev: ## Run Tauri dev server (Vite + Rust backend)
	cd $(TAURI_DIR) && cargo tauri dev

.PHONY: dev-ui
dev-ui: ## Run Vite dev server only (no Tauri backend, port 1420)
	cd $(UI_DIR) && pnpm dev

# ─── Build ──────────────────────────────────────────────────────────────────

.PHONY: build
build: ## Build production bundle (frontend + Tauri)
	cd $(TAURI_DIR) && cargo tauri build

.PHONY: build-ui
build-ui: ## Build frontend only (vite build)
	cd $(UI_DIR) && pnpm build

.PHONY: build-rust
build-rust: ## Build Rust backend only
	cd $(TAURI_DIR) && cargo build --release

# ─── Type Checking ──────────────────────────────────────────────────────────

.PHONY: typecheck
typecheck: ## Run TypeScript type checking
	cd $(UI_DIR) && npx tsc --noEmit

.PHONY: clippy
clippy: ## Run Rust clippy lints
	cd $(TAURI_DIR) && cargo clippy -- -D warnings

.PHONY: check
check: typecheck clippy ## Run both TypeScript and Rust checks

# ─── Testing ────────────────────────────────────────────────────────────────

.PHONY: test
test: ## Run all frontend unit tests (vitest)
	cd $(UI_DIR) && npx vitest run

.PHONY: test-watch
test-watch: ## Run frontend tests in watch mode
	cd $(UI_DIR) && npx vitest

.PHONY: test-rust
test-rust: ## Run Rust backend tests
	cd $(TAURI_DIR) && cargo test

.PHONY: test-e2e
test-e2e: ## Run Playwright E2E tests (requires running dev server)
	cd $(UI_DIR) && npx playwright test

.PHONY: test-all
test-all: test test-rust ## Run all unit tests (frontend + backend)

# ─── Code Quality ───────────────────────────────────────────────────────────

.PHONY: fmt
fmt: ## Format all code (prettier + rustfmt)
	cd $(UI_DIR) && npx prettier --write "src/**/*.{ts,tsx}"
	cd $(TAURI_DIR) && cargo fmt

.PHONY: fmt-check
fmt-check: ## Check formatting without writing
	cd $(UI_DIR) && npx prettier --check "src/**/*.{ts,tsx}" || true
	cd $(TAURI_DIR) && cargo fmt --check

.PHONY: lint
lint: ## Run ESLint on frontend
	cd $(UI_DIR) && npx eslint src --ext .ts,.tsx || true

# ─── Bindings ───────────────────────────────────────────────────────────────

.PHONY: bindings
bindings: ## Regenerate TypeScript bindings from Rust (tauri-specta)
	cd $(TAURI_DIR) && cargo test -p helios-studio export_bindings -- --nocapture

# ─── Release ────────────────────────────────────────────────────────────────

.PHONY: release
release: check test build ## Full release pipeline: check → test → build
	@echo "$(GREEN)✓ Release build complete$(RESET)"
	@echo "  Binary: $(TAURI_DIR)/target/release/bundle/"

.PHONY: release-debug
release-debug: ## Build debug bundle (faster, not optimized)
	cd $(TAURI_DIR) && cargo tauri build --debug

# ─── Utilities ──────────────────────────────────────────────────────────────

.PHONY: clean
clean: ## Clean all build artifacts
	cd $(UI_DIR) && rm -rf dist node_modules/.vite
	cd $(TAURI_DIR) && cargo clean

.PHONY: stats
stats: ## Show project statistics
	@echo "$(CYAN)Frontend:$(RESET)"
	@echo "  Components: $$(find $(UI_DIR)/src/components -name '*.tsx' | wc -l | tr -d ' ')"
	@echo "  Hooks:      $$(find $(UI_DIR)/src/hooks -name '*.ts' ! -path '*__tests__*' | wc -l | tr -d ' ')"
	@echo "  Stores:     $$(find $(UI_DIR)/src/stores -name '*.ts' | wc -l | tr -d ' ')"
	@echo "  Tests:      $$(find $(UI_DIR)/src -name '*.test.*' | wc -l | tr -d ' ')"
	@echo ""
	@echo "$(CYAN)Backend:$(RESET)"
	@echo "  Rust files: $$(find $(TAURI_DIR)/src -name '*.rs' | wc -l | tr -d ' ')"
	@echo "  IPC cmds:   $$(grep -c 'ipc::' $(TAURI_DIR)/src/lib.rs)"
	@echo ""
	@echo "$(CYAN)Git:$(RESET)"
	@echo "  Commits:    $$(git log --oneline | wc -l | tr -d ' ')"
	@echo "  Branch:     $$(git branch --show-current)"

.PHONY: gaps
gaps: ## Show remaining competitive gaps
	@echo "$(YELLOW)Remaining gaps:$(RESET)"
	@echo "  $(YELLOW)A3$(RESET) Drag-drop pane layout     — 1-2 days (react-grid-layout)"
	@echo "  $(YELLOW)A4$(RESET) Real PTY terminal          — 2-3 days (portable-pty + xterm.js)"
	@echo "  $(YELLOW)B2$(RESET) Cloud routines/scheduler   — 1-2 days (tokio backend timer)"
	@echo ""
	@echo "$(GREEN)Closed this session:$(RESET) 15 gaps"
	@echo "  B1 Schedule executor, A2 Session filter, B3 Notifications,"
	@echo "  E1 Error boundaries, E5 React.memo, E3 Keyboard nav,"
	@echo "  E4 Skeletons, A7 PDF renderer, B5 Session resume,"
	@echo "  B4 Memory suggestions + 5 from previous iterations"

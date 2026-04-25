/**
 * Chat center pane — flex-1, content max-width 760px centered.
 * Phase 2: empty state with placeholder copy from UI-SPEC copywriting contract.
 * Phase 3: real composer + streaming messages.
 */
export function ChatPane() {
  return (
    <div
      data-testid="chat-pane"
      className="flex-1 flex flex-col min-w-0 bg-[var(--color-bg-deep)]"
    >
      {/* Messages area */}
      <div className="flex-1 flex items-center justify-center">
        <div
          className="w-full px-[var(--spacing-md)]"
          style={{ maxWidth: "var(--layout-chat-max-width)" }}
        >
          <h1 className="text-display text-center text-[var(--color-fg-primary)]">
            What do you want to create?
          </h1>
        </div>
      </div>

      {/* Composer placeholder */}
      <div
        className="mx-auto w-full px-[var(--spacing-md)] pb-[var(--spacing-lg)]"
        style={{ maxWidth: "var(--layout-chat-max-width)" }}
      >
        <div
          className="flex items-center bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] px-[var(--spacing-md)]"
          style={{
            minHeight: "var(--spacing-composer-min-h)",
            borderRadius: "var(--layout-composer-radius)",
          }}
        >
          <span className="text-body text-[var(--color-fg-tertiary)] select-none">
            Describe what you want to build...
          </span>
        </div>
      </div>
    </div>
  );
}

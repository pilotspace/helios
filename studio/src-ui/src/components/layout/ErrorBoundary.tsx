import { Component, type ReactNode, type ErrorInfo } from "react";
import { AlertTriangle, RotateCcw } from "lucide-react";

interface Props {
  children: ReactNode;
  label: string;
}

interface State {
  hasError: boolean;
  error: Error | null;
}

export class ErrorBoundary extends Component<Props, State> {
  state: State = { hasError: false, error: null };

  static getDerivedStateFromError(error: Error): State {
    return { hasError: true, error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error(`[ErrorBoundary:${this.props.label}]`, error, info.componentStack);
  }

  handleReset = () => {
    this.setState({ hasError: false, error: null });
  };

  render() {
    if (this.state.hasError) {
      return (
        <div
          className="flex flex-col items-center justify-center gap-[12px] p-[24px] h-full"
          style={{ background: "var(--color-bg-deep)" }}
          role="alert"
        >
          <AlertTriangle size={24} style={{ color: "var(--color-warning, #E0B050)" }} />
          <p
            className="text-[14px] font-[500] text-center"
            style={{ color: "var(--color-fg-primary)" }}
          >
            {this.props.label} encountered an error
          </p>
          <p
            className="text-[12px] text-center max-w-[320px]"
            style={{ color: "var(--color-fg-tertiary)" }}
          >
            {this.state.error?.message ?? "An unexpected error occurred."}
          </p>
          <button
            onClick={this.handleReset}
            className="flex items-center gap-[6px] rounded-[8px] px-[12px] py-[6px] text-[13px] font-[450] transition-colors hover:bg-[var(--color-bg-raised)]"
            style={{
              color: "var(--color-fg-primary)",
              border: "1px solid var(--color-border-subtle)",
            }}
          >
            <RotateCcw size={14} />
            Try again
          </button>
        </div>
      );
    }

    return this.props.children;
  }
}

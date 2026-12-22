import { Component, type ErrorInfo, type ReactNode } from "react";
import { logError } from "../lib/errors";

/** A page that breaks shows this instead of an empty window, and the error goes to the log. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    logError("render", error, info.componentStack ?? "");
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div role="alert" className="mx-auto max-w-md px-6 py-24 text-center">
        <h1 className="text-xl font-semibold text-fg">This page stopped working</h1>
        <p className="mt-2 text-sm text-fg-2">Your records are safe. The problem was written to the log on this computer.</p>
        <button
          type="button"
          onClick={() => window.location.reload()}
          className="mt-6 inline-flex h-10 items-center rounded-lg bg-fg px-4 text-sm font-medium text-page"
        >
          Open the app again
        </button>
      </div>
    );
  }
}

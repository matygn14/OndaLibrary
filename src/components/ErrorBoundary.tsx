import { Component, type ReactNode } from "react";

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

/**
 * Last-resort boundary around the whole app tree. An uncaught exception in
 * a component's render used to unmount the entire React tree, leaving only
 * the empty #root over the body background — the "window painted with the
 * background color" symptom. With a boundary in place the error is shown
 * (and logged) instead of a blank window, and the app stays usable.
 */
export default class ErrorBoundary extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: { componentStack?: string }) {
    console.error("Uncaught render error:", error, info.componentStack);
  }

  render() {
    if (this.state.error) {
      return (
        <div
          role="alert"
          style={{
            padding: "24px",
            margin: "12px",
            border: "1px solid #555",
            borderRadius: "8px",
            color: "#f56565",
            background: "#1a1d24",
            fontFamily: "system-ui, sans-serif",
          }}
        >
          <strong>Error en la interfaz.</strong>
          <p>
            Se produjo un error al dibujar una parte de la app:{" "}
            <code>{String(this.state.error)}</code>
          </p>
          <button
            onClick={() => this.setState({ error: null })}
            style={{
              padding: "6px 14px",
              cursor: "pointer",
              borderRadius: "6px",
              border: "1px solid #555",
              background: "#2a2e38",
              color: "#e6e6e6",
            }}
          >
            Reintentar
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

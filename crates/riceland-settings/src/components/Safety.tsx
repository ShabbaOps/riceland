import { Component, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";

export class Safety extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null as string | null };

  static getDerivedStateFromError(e: unknown) {
    return { error: String(e) };
  }

  onKey = (e: KeyboardEvent) => {
    if (this.state.error && e.key === "Escape") invoke("win_close");
  };

  componentDidMount() {
    window.addEventListener("keydown", this.onKey);
  }

  componentDidCatch() {
    invoke("studio_ready");
  }

  componentWillUnmount() {
    window.removeEventListener("keydown", this.onKey);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="app-broke">
        <p role="alert">{this.state.error}</p>
        <button className="btn" onClick={() => invoke("win_close")}>
          Close
        </button>
      </div>
    );
  }
}

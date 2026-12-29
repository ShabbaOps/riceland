import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { Safety } from "./components/Safety";
import "./index.css";

async function start() {
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { installBrowserBackend } = await import("./dev/browserBackend");
    installBrowserBackend();
  }
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <Safety><App /></Safety>
    </React.StrictMode>
  );
}

start();

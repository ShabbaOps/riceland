import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Canvas } from "../types";

declare global {
  interface Screen extends EventTarget {}
}

export function useCanvas(): Canvas {
  const [canvas, setCanvas] = useState<Canvas>({
    width: window.innerWidth,
    height: window.innerHeight,
    windows: null,
    tray: null,
    media: null,
    open: [],
  });
  useEffect(() => {
    const read = () => invoke<Canvas>("get_canvas").then(setCanvas, () => undefined);
    read();
    window.addEventListener("focus", read);
    window.addEventListener("resize", read);
    screen.addEventListener?.("change", read);
    return () => {
      window.removeEventListener("focus", read);
      window.removeEventListener("resize", read);
      screen.removeEventListener?.("change", read);
    };
  }, []);
  return canvas;
}

import { createContext, useContext, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AppEntry, PinnedApp } from "../types";

export interface AppShelf {
  list: AppEntry[];
  icons: Record<string, string>;
}

export const pinIcon = (p: PinnedApp) => p.icon_path || p.path;

const Apps = createContext<AppShelf>({ list: [], icons: {} });

export const AppsProvider = Apps.Provider;
export const useApps = () => useContext(Apps);

export function useAppShelf(pins: PinnedApp[] | undefined, open: string[]): AppShelf {
  const [list, setList] = useState<AppEntry[]>([]);
  const [files, setFiles] = useState<Record<string, string>>({});
  const paths = JSON.stringify([...(pins ?? []).map(pinIcon), ...open]);

  useEffect(() => {
    invoke<AppEntry[]>("list_apps").then(setList, () => setList([]));
  }, []);
  useEffect(() => {
    const wanted = JSON.parse(paths) as string[];
    if (wanted.length > 0)
      invoke<Record<string, string>>("file_icons", { paths: wanted }).then(setFiles, () => setFiles({}));
  }, [paths]);

  const icons = { ...files };
  for (const app of list) if (app.icon) icons[app.target] = app.icon;
  return { list, icons };
}

const FAMILIAR = /^(file explorer|microsoft edge|google chrome|firefox|brave|terminal|spotify|discord|steam)$/i;

export function familiar(list: AppEntry[], count: number): AppEntry[] {
  const drawn = list.filter((a) => a.icon);
  const known = drawn.filter((a) => FAMILIAR.test(a.name));
  return [...known, ...drawn.filter((a) => !known.includes(a))].slice(0, count);
}

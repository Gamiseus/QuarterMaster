import { listen } from "@tauri-apps/api/event";
import { call } from "../api";
import { commands, type EngineOpen } from "../bindings";
import { isMock } from "../events";
import type { Page } from "../stores/app.svelte";

/** This page is QM Engine's window, not the launcher's. */
export const inEngine = typeof location !== "undefined" && new URLSearchParams(location.search).get("window") === "engine";

const ENGINE_EVENT = "qm://engine";
const MOCK_OPEN = "qm-mock-engine";

/** Shows QM Engine's window: with a mod in it, its workspace copy to edit or the installed one to read. */
export async function showEngine(mod?: { id: string; name: string; version: string }, workspace = false, patch?: string): Promise<void> {
  const what: EngineOpen | null = mod ? { id: mod.id, name: mod.name, version: mod.version, workspace, patch: patch ?? null } : null;
  if (isMock()) {
    // The mock has one page: it goes to the other window's address.
    sessionStorage.setItem(MOCK_OPEN, JSON.stringify(what));
    location.href = "/?window=engine";
    return;
  }
  await call(commands.engineWindowOpen(what));
}

/** Shows the launcher's window on one of its pages. */
export async function showLauncher(page: Page): Promise<void> {
  if (isMock()) location.href = "/";
  else await call(commands.launcherWindowOpen(page));
}

/** Calls `open` with each mod this window is asked to show. Returns the unsubscribe. */
export function onEngineOpen(open: (what: EngineOpen) => void): () => void {
  if (isMock()) {
    const what = JSON.parse(sessionStorage.getItem(MOCK_OPEN) ?? "null") as EngineOpen | null;
    sessionStorage.removeItem(MOCK_OPEN);
    if (what) open(what);
    return () => {};
  }
  let gone = false;
  let unlisten = () => {};
  const take = () =>
    call(commands.engineOpenTake())
      .then((what) => {
        if (what && !gone) open(what);
      })
      .catch(() => {});
  listen(ENGINE_EVENT, () => void take())
    .then((fn) => {
      if (gone) fn();
      else unlisten = fn;
    })
    .catch((e: unknown) => console.error("engine listen failed", e));
  void take();
  return () => {
    gone = true;
    unlisten();
  };
}

import { MediaQuery } from "svelte/reactivity";
import type { Theme } from "./form";

const LIGHT: readonly string[] = ["light", "paper", "desert"];
const KEY = "qm.look.last";
const windowsLight = new MediaQuery("prefers-color-scheme: light");

/** Whether the theme (or Windows, for "system") is a light one. */
export function isLight(theme: string | undefined): boolean {
  return theme === undefined || theme === "system" ? windowsLight.current : LIGHT.includes(theme);
}

/** The theme the button in the title bar goes to: the last one used of the other kind. */
export function otherLook(theme: string | undefined): Theme {
  const light = isLight(theme);
  let last: Partial<Record<"light" | "dark", Theme>> = {};
  try {
    last = JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {};
    localStorage.setItem(KEY, JSON.stringify({ ...last, [light ? "light" : "dark"]: theme }));
  } catch {
    // Storage can be blocked: then it is always Paper or Graphite.
  }
  const back = last[light ? "dark" : "light"];
  if (back === "system" && isLight("system") !== light) return back;
  return back && back !== "system" && LIGHT.includes(back) !== light ? back : light ? "graphite" : "paper";
}

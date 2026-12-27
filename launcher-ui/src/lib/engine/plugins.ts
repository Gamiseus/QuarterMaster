/** What QM Engine and its plugins say to each other, and which files are a plugin's things. */
import type { EngineEntry, PluginInfo, PluginKind } from "../bindings";

/** One row of a panel a plugin describes; QM Engine draws it with its own controls. */
export type PanelRow =
  | { kind: "head"; text: string }
  | { kind: "title"; text: string; note?: string }
  | { kind: "text"; text: string; tone?: Tone }
  | { kind: "line" }
  | { kind: "buttons"; items: { id: string; label: string; on?: boolean; off?: boolean; tip?: string }[] }
  | { kind: "number"; id: string; label: string; value: string; unit?: string; tip?: string; note?: string; counts?: boolean; changed?: boolean; clear?: boolean }
  | { kind: "field"; id: string; label: string; value: string; tip?: string }
  | { kind: "check"; id: string; label: string; on: boolean; tip?: string }
  | { kind: "color"; id: string; label: string; value: string; tip?: string }
  | { kind: "choice"; id: string; label: string; value: string; options: { value: string; label: string }[]; tip?: string }
  | { kind: "item"; id: string; text: string; right?: string; on?: boolean; dim?: boolean; deep?: number; tip?: string };

export type Tone = "dim" | "good" | "bad" | "set";

export interface PluginState {
  title?: string;
  /** What is open: the kind's id and the thing's name. */
  open?: { kind: string; id: string };
  dirty?: boolean;
  undo?: boolean;
  redo?: boolean;
  hint?: string;
  tone?: Tone;
}

/** A thing of a plugin's kind: the name is the part of the path under the star, or under two stars
 * for a file in any folder. */
export interface PluginThing {
  id: string;
  path: string;
}

/** The mod's files that are things of `kind`. */
export function thingsOf(kind: PluginKind, tree: EngineEntry[]): PluginThing[] {
  const plain = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const pattern = kind.files.split("**/").map((p) => p.split("*").map(plain).join("([^/]+)")).join("(?:(.+)/)?");
  const re = new RegExp(`^${pattern}$`, "i");
  const folderOf = (path: string) => path.slice(0, path.lastIndexOf("/") + 1);
  const others = new Set(tree.filter((e) => !e.folder && kind.unless?.includes(e.path.slice(folderOf(e.path).length))).map((e) => folderOf(e.path)));
  return tree.flatMap((e) => {
    const m = e.folder || others.has(folderOf(e.path)) ? null : re.exec(e.path);
    return m ? [{ id: m[1] ?? e.path, path: e.path }] : [];
  });
}

/** The files that belong to those things: all of a thing's folder when it has one. */
export function filesOf(kind: PluginKind, tree: EngineEntry[]): string[] {
  const slash = kind.files.lastIndexOf("/");
  const foldered = slash > kind.files.indexOf("*") && kind.files.includes("*") && !kind.files.includes("**");
  return thingsOf(kind, tree).map((x) => (foldered ? x.path.slice(0, x.path.lastIndexOf("/") + 1) : x.path));
}

export const hasThings = (p: PluginInfo, tree: EngineEntry[]): boolean => p.kinds.some((k) => thingsOf(k, tree).length > 0);

const KEYS: Record<string, string> = { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down", Enter: "return", " ": "space", PageUp: "pageup", PageDown: "pagedown" };
/** A key's name in LOVE. */
export const keyName = (key: string): string => KEYS[key] ?? key.toLowerCase();

/** The page's colours as numbers from 0 to 1, for what a plugin draws itself. */
export function themeColours(): Record<string, [number, number, number]> {
  const names = { canvas: "canvas", panel: "panel", raised: "raised", field: "field", border: "border", text: "text", dim: "text-muted", ok: "ok", warn: "warn", danger: "danger", info: "info" };
  const probe = document.body.appendChild(document.createElement("i"));
  const context = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  const out: Record<string, [number, number, number]> = {};
  for (const [name, token] of Object.entries(names)) {
    probe.style.color = `var(--qm-${token})`;
    if (!context) break;
    context.fillStyle = getComputedStyle(probe).color;
    context.fillRect(0, 0, 1, 1);
    const [r, g, b] = context.getImageData(0, 0, 1, 1).data;
    out[name] = [r / 255, g / 255, b / 255];
  }
  probe.remove();
  return out;
}

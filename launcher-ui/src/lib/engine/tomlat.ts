/** Where a place in a TOML text is: its table, the key it is at, and whether it is in that key's
 * value. Pure functions over the text. */
import type { KeyStep } from "../bindings";
import { tomlPathAt } from "./complete";
import { fieldsAt } from "./inspect";
import type { Field } from "./mapedit";

export interface TomlPlace {
  /** The tables it is in, those written on the line itself (`stats = { damage = 5 }`) with them. */
  path: string[];
  key: string;
  /** In the value: what is typed of it so far, and where that starts on the line. */
  value: { text: string; from: number; quoted: boolean } | null;
}

/** The keys open on a line up to a column: `stats = { damage = 1` is stats, damage. */
export function lineAt(line: string, column: number): { open: string[]; key: string; value: TomlPlace["value"] } | null {
  const open: string[] = [];
  /** How many lists are open in the value here, and in those of the tables around it. */
  let lists = 0;
  const outer: number[] = [];
  let key = "";
  let start = 0;
  let inValue = false;
  for (let i = 0; i < column; i++) {
    const c = line[i];
    if (c === "#") {
      const end = line.indexOf("\n", i);
      if (end < 0 || end >= column) return null;
      i = end;
      start = end + 1;
    } else if (c === '"' || c === "'") {
      const end = line.indexOf(c, i + 1);
      if (end < 0 || end >= column) return inValue ? { open, key, value: { text: line.slice(i + 1, column), from: i + 1, quoted: true } } : null;
      i = end;
    } else if (c === "=" && !inValue) {
      key = line.slice(start, i).trim().replace(/^["']|["']$/g, "");
      inValue = true;
      start = i + 1;
    } else if (inValue && c === "{") {
      open.push(key);
      outer.push(lists);
      lists = 0;
      inValue = false;
      start = i + 1;
    } else if (c === "}") {
      key = open.pop() ?? "";
      lists = outer.pop() ?? 0;
      inValue = true;
      start = i + 1;
    } else if (c === "," || c === "[") {
      if (inValue && c === "[") lists++;
      // In a list the key stays; in a table on one line the next key begins.
      if (inValue && c === "," && open.length > 0 && lists === 0) inValue = false;
      start = i + 1;
    } else if (c === "]") lists = Math.max(0, lists - 1);
  }
  if (!inValue) return { open, key: line.slice(start, column).trim(), value: null };
  const text = line.slice(start, column);
  const lead = text.length - text.trimStart().length;
  return { open, key, value: { text: text.trimStart(), from: start + lead, quoted: false } };
}

/** Where the key begins whose list is still open at the start of a line; else that line's start. */
function keyStart(text: string, line: number): number {
  for (let from = line; from > 0; ) {
    from = from < 2 ? 0 : text.lastIndexOf("\n", from - 2) + 1;
    const above = text.slice(from, line);
    if (/^\s*\[\[?[\w."'\s-]+\]\]?\s*(#.*)?(\r?\n|$)/.test(above) || line - from > 20_000) break;
    if (!/^\s*[\w."'-]+\s*=/.test(above)) continue;
    const bare = above.replace(/"[^"\n]*"|'[^'\n]*'|#.*/g, "");
    return bare.split("[").length > bare.split("]").length ? from : line;
  }
  return line;
}

export function placeAt(text: string, offset: number): TomlPlace | null {
  const line = text.lastIndexOf("\n", offset - 1) + 1;
  const from = keyStart(text, line);
  const end = text.indexOf("\n", offset);
  const at = lineAt(text.slice(from, end < 0 ? undefined : end), offset - from);
  if (!at) return null;
  const value = at.value && { ...at.value, from: at.value.from - (line - from) };
  return { path: [...tomlPathAt(text, offset), ...at.open], key: at.key, value };
}

/** A key of a table in a file, by the table's name as its header has it: an entry of a list needs no number. */
export function fieldAt(file: string, path: string[], key: string): Field | null {
  let at: KeyStep[] = [];
  for (const p of path) {
    at = [...at, p];
    if (fieldsAt(file, at).length === 0 && fieldsAt(file, [...at, 0]).length > 0) at = [...at, 0];
  }
  return fieldsAt(file, at).find((f) => f.key === key) ?? null;
}

/** The table a key's names depend on: the last that is one of the file's own, not `stats`. */
export const tableOf = (path: string[]): string => path[0] === "allied" || path[0] === "axis" || path[0] === "faction" ? (path[1] ?? "") : (path[0] ?? "");

/** What a word in a file stands for, said beside it when the pointer rests there. */
import type { ApiFunction, EngineSymbol } from "../bindings";
import { t } from "../i18n.svelte";
import { outline } from "../stores/outline.svelte";
import { partsOf } from "./inspect";
import { aboutOf, gameText, nameOf } from "./keys";
import { fieldAt, placeAt, tableOf } from "./tomlat";

export interface Said {
  from: number;
  to: number;
  head: string;
  /** Further lines, plain text. */
  lines: string[];
}

/** The word or the quoted text at a place. */
function wordAt(text: string, offset: number, quoted: boolean): { from: number; to: number; text: string; inQuotes: boolean } | null {
  const from = text.lastIndexOf("\n", offset - 1) + 1;
  const end = text.indexOf("\n", offset);
  const line = text.slice(from, end < 0 ? undefined : end);
  for (const m of line.matchAll(quoted ? /"([^"]*)"|'([^']*)'|[\p{L}_][\p{L}\p{N}_.:-]*/gu : /[\p{L}_][\p{L}\p{N}_.:]*/gu)) {
    const at = from + m.index;
    if (at <= offset && offset <= at + m[0].length) return { from: at, to: at + m[0].length, text: m[1] ?? m[2] ?? m[0], inQuotes: m[1] !== undefined || m[2] !== undefined };
  }
  return null;
}

/** A Lua name: one of QuarterMaster's functions, or the game's own. */
export function luaSaid(text: string, offset: number, api: ApiFunction[], symbols: EngineSymbol[]): Said | null {
  const w = wordAt(text, offset, false);
  if (!w) return null;
  const fn = api.find((f) => f.name === w.text);
  if (fn) return { from: w.from, to: w.to, head: `${fn.name}${fn.args}`, lines: [fn.about].filter(Boolean) };
  const game = symbols.find((s) => s.name === w.text);
  return game ? { from: w.from, to: w.to, head: game.signature.replace(/^function/, game.name) || game.name, lines: [t("modengine.hover.the_games", { file: game.file, line: game.line })] } : null;
}

/** A key of a table, with what it does and the game's value there, or a name in quotes. */
export function tomlSaid(path: string, text: string, offset: number): Said | null {
  const w = wordAt(text, offset, true);
  if (!w || text[w.from] === "[") return null;
  const lineNo = text.slice(0, w.from).split("\n").length;
  if (w.inQuotes) {
    const row = [...outline.mine.values()].flat().find((r) => r.id === w.text && !r.things.some((x) => x.file === path && x.line === lineNo));
    const label = row?.label ?? [...outline.mine.keys()].map((k) => outline.any(k, w.text)?.label).find(Boolean);
    return label && label !== w.text ? { from: w.from, to: w.to, head: label, lines: [] } : null;
  }
  // Only a key: what stands before its "=".
  if (!/^\s*=/.test(text.slice(w.to, w.to + 20))) return null;
  const place = placeAt(text, w.from);
  if (!place || place.value) return null;
  const f = fieldAt(path, place.path, w.text);
  if (!f) return null;
  const table = tableOf(place.path);
  const stat = ["stats", "scale", "add"].includes(place.path.at(-1) ?? "");
  const row = outline.at(path, lineNo);
  const part = row && outline.data ? partsOf(row, { outline: outline.data, game: outline.game }).find((p) => p.file === path && p.at !== null) : undefined;
  const theirs = gameText(part?.game[stat ? `stats.${w.text}` : w.text] ?? part?.game[w.text]);
  return {
    from: w.from,
    to: w.to,
    head: nameOf(w.text, stat),
    lines: [aboutOf(table, w.text, f.help), f.options?.length ? t("modengine.hover.one_of", { list: f.options.slice(0, 20).join(", ") + (f.options.length > 20 ? ", ..." : "") }) : "", theirs ? t("modengine.hover.game_has", { value: theirs }) : ""].filter(Boolean),
  };
}

/** CodeMirror completion sources for QM Engine's editor, built on the lists in complete.ts. */
import type { Completion, CompletionContext, CompletionResult, CompletionSource } from "@codemirror/autocomplete";
import type { ApiFunction, EngineSymbol } from "../bindings";
import { outline } from "../stores/outline.svelte";
import { luaNames, manifestKeys, tomlKeysFor, type Suggestion } from "./complete";
import { namedKind } from "./inspect";
import { offersFor } from "./offers";
import { languageOf } from "./text";
import { words } from "./things";
import { fieldAt, placeAt, tableOf } from "./tomlat";

function toCompletion(s: Suggestion, apply?: string): Completion {
  return { label: s.label, detail: s.detail || undefined, info: s.info || undefined, type: s.kind, apply };
}

/** Lua: names as they are typed, dots and colons included (`QM.Menu`, `obj:method`). */
function luaSource(symbols: () => EngineSymbol[], api: () => ApiFunction[]): CompletionSource {
  return (ctx: CompletionContext): CompletionResult | null => {
    const word = ctx.matchBefore(/[A-Za-z_][\w.:]*/);
    if (!word || (word.from === word.to && !ctx.explicit)) return null;
    // Not inside a comment or a string on this line.
    const line = ctx.state.doc.lineAt(ctx.pos);
    const before = line.text.slice(0, word.from - line.from);
    if (before.includes("--") || (before.split('"').length - 1) % 2 === 1 || (before.split("'").length - 1) % 2 === 1) return null;
    const options = luaNames(symbols(), api(), word.text).map((s) => toCompletion(s));
    return options.length ? { from: word.from, options, validFor: /^[\w:]*(\.[\w:]*)?$/ } : null;
  };
}

/** TOML: what a key takes, in its value: its words, yes and no, the things or files it names. */
async function valuesAt(path: string, ctx: CompletionContext): Promise<CompletionResult | null> {
  const place = placeAt(ctx.state.doc.toString(), ctx.pos);
  if (!place?.value) return null;
  const f = fieldAt(path, place.path, place.key);
  if (!f) return null;
  const { text, from, quoted } = place.value;
  if (!quoted && (text !== "" && !/^\w+$/.test(text) || (text === "" && !ctx.explicit))) return null;
  const table = tableOf(place.path);
  const kind = namedKind(f, table);
  if (kind) await outline.readGame(kind);
  const named = offersFor(f, table);
  const items = named.length > 0 ? named : (f.options ?? []).map((value) => ({ value, label: words(value) }));
  const line = ctx.state.doc.lineAt(ctx.pos);
  const options: Completion[] =
    f.kind === "bool" && !quoted
      ? ["true", "false"].map((label) => ({ label, type: "keyword" }))
      : items.map((i) => ({ label: i.value, detail: i.label && i.label !== i.value ? i.label : undefined, type: "constant", apply: quoted ? undefined : JSON.stringify(i.value) }));
  // Inside the quotes an id may have any letter; the name beside it is not looked through.
  return options.length > 0 ? { from: line.from + from, options, validFor: quoted ? /^[^"']*$/ : /^\w*$/ } : null;
}

/** TOML: the keys of the table the cursor is in, at the start of a line. */
function tomlSource(path: string): CompletionSource {
  return (ctx: CompletionContext): CompletionResult | null | Promise<CompletionResult | null> => {
    const line = ctx.state.doc.lineAt(ctx.pos);
    const before = line.text.slice(0, ctx.pos - line.from);
    if (!/^\s*[A-Za-z0-9_-]*$/.test(before) || placeAt(ctx.state.doc.toString(), ctx.pos)?.value) return valuesAt(path, ctx);
    const word = ctx.matchBefore(/[A-Za-z0-9_-]*/);
    if (!word || (word.from === word.to && !ctx.explicit)) return null;
    const keys = tomlKeysFor(path, ctx.state.doc.toString(), ctx.pos);
    if (keys.length === 0) return null;
    return { from: word.from, options: keys.map((k) => toCompletion(k, `${k.label} = `)), validFor: /^[A-Za-z0-9_-]*$/ };
  };
}

/** mod.json: the manifest's keys inside a quoted key at the top level. */
function manifestSource(): CompletionSource {
  return (ctx: CompletionContext): CompletionResult | null => {
    const word = ctx.matchBefore(/"[A-Za-z_]*/);
    if (!word) return null;
    const line = ctx.state.doc.lineAt(ctx.pos);
    const before = line.text.slice(0, word.from - line.from);
    // A key starts a line, or follows `{` or `,`; a value follows `:`.
    if (!/^\s*$|[{,]\s*$/.test(before)) return null;
    return {
      from: word.from + 1,
      options: manifestKeys().map((k) => toCompletion(k)),
      validFor: /^[A-Za-z_]*$/,
    };
  };
}

/** The completion source for a file, or undefined when nothing is offered for its kind. */
export function completionFor(path: string, symbols: () => EngineSymbol[], api: () => ApiFunction[]): CompletionSource | undefined {
  const lang = languageOf(path);
  if (lang === "lua") return luaSource(symbols, api);
  if (lang === "toml") {
    const lower = path.toLowerCase();
    const known = ["qm.toml", "quartermaster.toml", "faction.toml", "structures.toml", "sounds.toml"].includes(lower) || (lower.startsWith("qm/") && lower.endsWith(".toml"));
    return known ? tomlSource(path) : undefined;
  }
  if (path.toLowerCase() === "mod.json") return manifestSource();
  return undefined;
}

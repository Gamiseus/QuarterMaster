import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
// @ts-expect-error: a plain .mjs script, without types
import { hashKey, qmMessages } from "../../scripts/qm-messages.mjs";

const ROOT = join(__dirname, "..", "..");
const PACKS = join(ROOT, "..", "languages");
type Message = string | Record<string, string>;
const read = (path: string): Record<string, Message> => JSON.parse(readFileSync(path, "utf8"));
const en = read(join(ROOT, "src", "locales", "en.json"));
/** The language packs, without the example for translators. */
const CODES = readdirSync(PACKS).filter((c) => c !== "example");
const CODE = /^[a-z]{2,3}(-[A-Za-z0-9]{2,4}){0,2}$/;
/** Keys built at run time (`t("crash.hint." + id)`), so not found as literals in the source. */
const DYNAMIC_PREFIXES: string[] = ["modengine.hud.", "crash.hint.", "modengine.inspector.note_", "modengine.kind.", "mods.separator_dialog.colour_", "qm."];

const args = (m: Message): Set<string> => {
  const texts = typeof m === "string" ? [m] : Object.values(m);
  return new Set(texts.flatMap((s) => [...s.matchAll(/\{(\w+)\}/g)].map((x) => x[1])));
};

/** The <b>, <code> and <kbd> marks of a message, sorted (RichText draws them). */
const tags = (m: Message): string[] => {
  const texts = typeof m === "string" ? [m] : Object.values(m).slice(0, 1);
  return texts.flatMap((s) => [...s.matchAll(/<\/?(b|code|kbd)>/g)].map((x) => x[0])).sort();
};

function sourceFiles(dir: string): string[] {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile() && /\.(ts|svelte)$/.test(e.name))
    .map((e) => join(e.parentPath, e.name));
}

describe("locale files", () => {

  it("each pack's launcher texts have English's shape and no new arguments", () => {
    for (const code of CODES) {
      const file = `languages/${code}/launcher.json`;
      expect(CODE.test(code), `${code}: name the folder after a language code such as de or pt-BR`).toBe(true);
      if (!existsSync(join(PACKS, code, "launcher.json"))) continue;
      const lang = read(join(PACKS, code, "launcher.json"));
      for (const [k, v] of Object.entries(lang)) {
        // A text English no longer has: nothing asks for it.
        if (en[k] === undefined) continue;
        expect(typeof v, `${file}: ${k}`).toBe(typeof en[k]);
        const allowed = args(en[k]);
        for (const a of args(v)) expect(allowed.has(a), `${file}: ${k} uses {${a}}, which English does not`).toBe(true);
        expect(tags(v), `${file}: ${k} must keep English's <b>, <code> and <kbd> marks`).toEqual(tags(en[k]));
      }
    }
  });

  it("each t() call gives the arguments its English message uses, and no others", () => {
    const problems: string[] = [];
    for (const file of sourceFiles(join(ROOT, "src"))) {
      if (file.endsWith("i18n.svelte.ts")) continue;
      const text = readFileSync(file, "utf8");
      for (const m of text.matchAll(/\b(?:t|tl|tEn)\(\s*"([a-z0-9_.]+)"\s*(,\s*\{)?/g)) {
        const msg = en[m[1]];
        if (msg === undefined) continue;
        // Arguments passed as a variable are not checked.
        if (!m[2] && /^\s*,/.test(text.slice((m.index ?? 0) + m[0].length))) continue;
        const wanted = args(msg);
        const given = new Set<string>();
        if (m[2]) {
          // The object literal's top-level keys (shorthand or key: value).
          let depth = 1;
          let i = (m.index ?? 0) + m[0].length;
          let body = "";
          for (; i < text.length && depth > 0; i++) {
            const c = text[i];
            if (c === "{" || c === "(" || c === "[") depth++;
            else if (c === "}" || c === ")" || c === "]") depth--;
            body += depth === 1 ? c : depth > 1 ? " " : "";
          }
          for (const k of body.matchAll(/(?:^|,)\s*(?:\.\.\.\s*)?(\w+)\s*(?=:|,|$)/g)) given.add(k[1]);
          if (/\.\.\./.test(body)) continue; // spread arguments: not checked
        }
        for (const a of wanted) if (!given.has(a)) problems.push(`${file}: ${m[1]} needs {${a}}`);
        for (const a of given) if (!wanted.has(a) && a !== "count") problems.push(`${file}: ${m[1]} is given ${a}, which its text does not use`);
      }
    }
    expect(problems).toEqual([]);
  });

  it("every key the source uses is in en.json, and every key in en.json is used", () => {
    const used = new Set<string>();
    const mentioned = new Set<string>();
    for (const file of sourceFiles(join(ROOT, "src"))) {
      if (file.endsWith("i18n.svelte.ts")) continue; // its doc comment shows t("key")
      const text = readFileSync(file, "utf8");
      for (const m of text.matchAll(/\b(?:t|tl|tEn)\(\s*"([a-z0-9_.]+)"/g)) used.add(m[1]);
      for (const m of text.matchAll(/<RichText\s+key="([a-z0-9_.]+)"/g)) used.add(m[1]);
      // Keys picked at run time (t(cond ? "a.b" : "a.c")) count as used where they are written.
      for (const m of text.matchAll(/"([a-z0-9_]+(?:\.[a-z0-9_]+)+)"/g)) mentioned.add(m[1]);
    }
    for (const k of used) expect(en[k], `${k} is used but not in en.json`).toBeDefined();
    for (const k of Object.keys(en)) {
      if (DYNAMIC_PREFIXES.some((p) => k.startsWith(p))) continue;
      expect(used.has(k) || mentioned.has(k), `${k} is in en.json but nothing uses it`).toBe(true);
    }
  });
});

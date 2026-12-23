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
const DYNAMIC_PREFIXES: string[] = ["crash.hint.", "mods.separator_dialog.colour_", "qm."];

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
  it("en.json is sorted and the example pack matches it (run npm run locales)", () => {
    const keys = Object.keys(en);
    expect(keys).toEqual([...keys].sort());
    const example: Record<string, Message> = {};
    for (const k of keys) {
      const v = en[k];
      example[k] = typeof v === "string" ? "" : Object.fromEntries(Object.keys(v).map((f) => [f, ""]));
    }
    expect(read(join(PACKS, "example", "launcher.json"))).toEqual(example);
  });

  it("English texts are filled in, and plural messages have an other form", () => {
    for (const [k, v] of Object.entries(en)) {
      if (typeof v === "string") expect(v, k).not.toBe("");
      else {
        expect(v.other, k).toBeTruthy();
        for (const s of Object.values(v)) expect(s, k).not.toBe("");
      }
    }
  });

  it("crash hints match the loader's English hints (qm-core crash.rs)", () => {
    const rs = readFileSync(join(ROOT, "..", "crates", "qm-core", "src", "crash.rs"), "utf8").replace(/\r\n/g, "\n");
    const block = rs.slice(rs.indexOf("const HINTS"), rs.indexOf("\n];", rs.indexOf("const HINTS")));
    const hints: Record<string, string> = {};
    for (const tup of block.matchAll(/\(\n([\s\S]*?)\n    \),/g)) {
      // Drop the raw regex strings (r"..." and r#"..."#), then the first string is the id and the last the hint.
      const plain = tup[1].replace(/r#"[\s\S]*?"#|r"[^"]*"/g, "");
      const strs = [...plain.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1].replace(/\\"/g, '"'));
      hints[`crash.hint.${strs[0]}`] = strs[strs.length - 1];
    }
    expect(Object.keys(hints).length).toBeGreaterThan(5);
    const ours = Object.fromEntries(Object.entries(en).filter(([k]) => k.startsWith("crash.hint.")));
    expect(ours).toEqual(hints);
  });

  it("the qm.* keys are QuarterMaster's messages as the Rust and Lua sources write them now (run npm run locales)", () => {
    const want: Record<string, string> = {};
    for (const text of (qmMessages() as Map<string, string>).keys()) want[hashKey(text)] = text;
    expect(Object.keys(want).length).toBeGreaterThan(1000);
    const ours = Object.fromEntries(Object.entries(en).filter(([k]) => k.startsWith("qm.")));
    expect(ours).toEqual(want);
  });

  it("the example pack has every game text of the packs, empty (run npm run locales)", () => {
    const want = new Set(CODES.flatMap((c) => Object.keys(read(join(PACKS, c, "game.json")))));
    const example = read(join(PACKS, "example", "game.json"));
    expect(new Set(Object.keys(example))).toEqual(want);
    expect(Object.values(example).every((v) => v === "")).toBe(true);
  });

  it("each pack's launcher texts have only English's keys, the same shape and no new arguments", () => {
    for (const code of CODES) {
      const file = `languages/${code}/launcher.json`;
      expect(CODE.test(code), `${code}: name the folder after a language code such as de or pt-BR`).toBe(true);
      if (!existsSync(join(PACKS, code, "launcher.json"))) continue;
      const lang = read(join(PACKS, code, "launcher.json"));
      for (const [k, v] of Object.entries(lang)) {
        expect(en[k], `${file}: ${k} is not a key in en.json`).toBeDefined();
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

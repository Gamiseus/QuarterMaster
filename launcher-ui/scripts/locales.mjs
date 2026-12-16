// Sorts src/locales/en.json by key and writes src/locales/example.json from it: the same keys with
// every text empty, for translators to copy (TRANSLATING.md). The `qm.*` keys, QuarterMaster's own
// messages (scripts/qm-messages.mjs), are made again from the Rust and Lua sources each run, and a
// language file's translations of messages that are gone are dropped. Run after adding or
// changing keys, or after changing a message in the Rust crates or the Lua runtimes:
//   npm run locales
// tests/unit/locales.test.ts fails while either file is out of date.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { hashKey, qmMessages } from "./qm-messages.mjs";

const dir = fileURLToPath(new URL("../src/locales/", import.meta.url));

/** en.json sorted by key, as text. */
export function sortedEnglish(en) {
  const out = {};
  for (const key of Object.keys(en).sort()) out[key] = en[key];
  return JSON.stringify(out, null, 2) + "\n";
}

/** The example file: every key of en.json, every text empty (a plural message keeps its forms). */
export function example(en) {
  const out = {};
  for (const key of Object.keys(en).sort()) {
    const v = en[key];
    out[key] = typeof v === "string" ? "" : Object.fromEntries(Object.keys(v).map((f) => [f, ""]));
  }
  return JSON.stringify(out, null, 2) + "\n";
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const en = JSON.parse(readFileSync(dir + "en.json", "utf8"));
  for (const key of Object.keys(en)) if (key.startsWith("qm.")) delete en[key];
  for (const text of qmMessages().keys()) {
    const key = hashKey(text);
    if (en[key] !== undefined && en[key] !== text) throw new Error(`${key} stands for two messages: pick another hash`);
    en[key] = text;
  }
  for (const file of readdirSync(dir)) {
    if (!file.endsWith(".json") || file === "en.json" || file === "example.json") continue;
    const lang = JSON.parse(readFileSync(dir + file, "utf8"));
    const gone = Object.keys(lang).filter((k) => k.startsWith("qm.") && en[k] === undefined);
    for (const k of gone) delete lang[k];
    if (gone.length) {
      writeFileSync(dir + file, JSON.stringify(lang, null, 2) + "\n");
      console.log(`${file}: dropped ${gone.length} translations of QuarterMaster messages that are gone`);
    }
  }
  writeFileSync(dir + "en.json", sortedEnglish(en));
  writeFileSync(dir + "example.json", example(en));
  console.log(`en.json sorted, example.json written: ${Object.keys(en).length} keys`);
}

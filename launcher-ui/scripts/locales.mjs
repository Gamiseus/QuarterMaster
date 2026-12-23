// Sorts src/locales/en.json by key and writes the example pack for translators to copy
// (TRANSLATING.md), ../languages/example: launcher.json with en.json's keys and game.json with the
// texts any pack has, every text empty. The `qm.*` keys, QuarterMaster's own messages
// (scripts/qm-messages.mjs), are made again from the Rust and Lua sources each run, and a pack's
// translations of launcher texts that are gone are dropped. Run after adding or
// changing keys, or after changing a message in the Rust crates or the Lua runtimes:
//   npm run locales
// tools/build-release.ps1 runs it too. A file that is right already is left alone, so nothing is built
// again for it. tests/unit/locales.test.ts fails while either file is out of date.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { hashKey, qmMessages } from "./qm-messages.mjs";

const dir = fileURLToPath(new URL("../src/locales/", import.meta.url));
const packs = fileURLToPath(new URL("../../languages/", import.meta.url));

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

/** Writes a file unless it holds `text` already, whatever its line endings. */
function write(path, text) {
  if (existsSync(path) && readFileSync(path, "utf8").replaceAll("\r\n", "\n") === text) return;
  writeFileSync(path, text);
  console.log(`changed: ${path}`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const en = JSON.parse(readFileSync(dir + "en.json", "utf8"));
  for (const key of Object.keys(en)) if (key.startsWith("qm.")) delete en[key];
  for (const text of qmMessages().keys()) {
    const key = hashKey(text);
    if (en[key] !== undefined && en[key] !== text) throw new Error(`${key} stands for two messages: pick another hash`);
    en[key] = text;
  }
  const game = {};
  for (const code of readdirSync(packs)) {
    if (code === "example") continue;
    for (const key of Object.keys(JSON.parse(readFileSync(`${packs}${code}/game.json`, "utf8")))) game[key] = "";
    const file = `${packs}${code}/launcher.json`;
    if (!existsSync(file)) continue;
    const lang = JSON.parse(readFileSync(file, "utf8"));
    const gone = Object.keys(lang).filter((k) => en[k] === undefined);
    for (const k of gone) delete lang[k];
    if (gone.length) {
      write(file, JSON.stringify(lang, null, 1) + "\n");
      console.log(`${code}: dropped ${gone.length} translations of launcher texts that are gone`);
    }
  }
  write(dir + "en.json", sortedEnglish(en));
  write(`${packs}example/launcher.json`, example(en));
  write(`${packs}example/game.json`, JSON.stringify(game, null, 1) + "\n");
  console.log(`en.json and the example pack are up to date: ${Object.keys(en).length} launcher texts, ${Object.keys(game).length} game texts`);
}

// How much of what QuarterMaster's Rust code writes the launcher can translate: the messages the
// Rust tests expect (assert_eq! against a string, so real output) matched against the qm.*
// templates in en.json, as I18n.qm does. Prints the ones no template matches: messages built from
// English pieces, which need a template of their own. A development aid, not part of the build:
//   node scripts/qm-coverage.mjs [--all]
import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { isProse } from "./qm-messages.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const CRATES = join(HERE, "..", "..", "crates");
const en = JSON.parse(readFileSync(join(HERE, "..", "src", "locales", "en.json"), "utf8"));

const templates = Object.entries(en)
  .filter(([k]) => k.startsWith("qm."))
  .map(([key, msg]) => {
    const parts = msg.split(/\{\d+\}/);
    const re = new RegExp(`^${parts.map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("([\\s\\S]*?)")}$`);
    return { key, re, anchor: parts.reduce((a, b) => (b.length > a.length ? b : a), ""), fixed: parts.join("").length };
  })
  .sort((a, b) => b.fixed - a.fixed);

/** Whether the launcher would translate the text: a template, a line at a time, or after "name: ". */
function covered(text) {
  for (const tp of templates) if (text.includes(tp.anchor) && tp.re.test(text)) return true;
  if (text.includes("\n")) return text.split("\n").every((l) => !isProse(l) || covered(l));
  const cut = text.indexOf(": ");
  return cut > 0 && covered(text.slice(cut + 2));
}

function files(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) {
      if (name !== "target") out.push(...files(p));
    } else if (name.endsWith(".rs")) out.push(p);
  }
  return out;
}

/** The top-level arguments of a macro call whose "(" ends just before `at`. */
function topArgs(src, at) {
  const out = [];
  let depth = 1;
  let cur = "";
  let q = false;
  for (let i = at; i < src.length; i++) {
    const c = src[i];
    if (q) {
      cur += c;
      if (c === "\\") cur += src[++i];
      else if (c === '"') q = false;
      continue;
    }
    if (c === '"') q = true;
    else if ("([{".includes(c)) depth++;
    else if (")]}".includes(c) && --depth === 0) break;
    if (c === "," && depth === 1) {
      out.push(cur);
      cur = "";
      continue;
    }
    cur += c;
  }
  out.push(cur);
  return out;
}

const seen = new Map();
for (const crate of ["qm-service", "qm-manager", "qm-schema", "qm-core"]) {
  for (const file of files(join(CRATES, crate))) {
    const src = readFileSync(file, "utf8").replace(/\r\n/g, "\n");
    // assert_eq!(x, "text") and assert_eq!("text", x): the expected text (not the third, the assertion's own message).
    for (const m of src.matchAll(/assert_eq!\(/g)) {
      const args = topArgs(src, (m.index ?? 0) + m[0].length).slice(0, 2);
      for (const a of args) {
        const lit = /^\s*"((?:[^"\\]|\\.)*)"\s*$/.exec(a);
        if (!lit) continue;
        const text = lit[1].replace(/\\n/g, "\n").replace(/\\"/g, '"').replace(/\\\\/g, "\\");
        if (!isProse(text)) continue;
        if (!seen.has(text)) seen.set(text, file.slice(CRATES.length + 1).replace(/\\/g, "/"));
      }
    }
  }
}
const missed = [...seen].filter(([text]) => !covered(text));
console.log(`${seen.size - missed.length} of ${seen.size} expected messages match a template`);
for (const [text, where] of process.argv.includes("--all") ? missed : missed.slice(0, 60)) console.log(`${where}\t${JSON.stringify(text)}`);

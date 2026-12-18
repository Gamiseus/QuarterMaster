// Lists text in the launcher's source that looks like it is shown to people and is not yet
// translated: text between tags, aria-label/title/placeholder/alt/label attributes, and
// sentence-like string literals in scripts. A helper for localising (TRANSLATING.md), not a
// check: it also lists strings that are fine in English only (log lines, file names).
//   node scripts/find-text.mjs [folder or file ...]     (default: src)
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";

const roots = process.argv.slice(2);
const files = [];
for (const r of roots.length ? roots : ["src"]) {
  if (statSync(r).isFile()) files.push(r);
  else
    for (const e of readdirSync(r, { recursive: true, withFileTypes: true }))
      if (e.isFile() && /\.(svelte|ts)$/.test(e.name) && !e.name.endsWith(".d.ts")) files.push(join(e.parentPath, e.name));
}

/** Text between tags and expressions in Svelte markup: [offset, trimmed text], skipping tags, {...} and <code>. */
function textSegments(markup) {
  const out = [];
  let i = 0, depth = 0, inTag = false, quote = "", start = -1, code = 0;
  const flush = (end) => {
    if (start >= 0 && code === 0) {
      const s = markup.slice(start, end).trim();
      if (s) out.push([start, s]);
    }
    start = -1;
  };
  for (; i < markup.length; i++) {
    const c = markup[i];
    if (quote) {
      if (c === quote && markup[i - 1] !== "\\") quote = "";
      continue;
    }
    if (depth > 0) {
      if (c === '"' || c === "'" || c === "`") quote = c;
      else if (c === "{") depth++;
      else if (c === "}") depth--;
      continue;
    }
    if (inTag) {
      if (c === "{") depth++;
      else if (c === '"' || c === "'") quote = c;
      else if (c === ">") inTag = false;
      continue;
    }
    if (c === "<" && /[A-Za-z\/!]/.test(markup[i + 1] ?? "")) {
      flush(i);
      const name = /^<\/?([A-Za-z]+)/.exec(markup.slice(i, i + 12))?.[1]?.toLowerCase();
      if (name === "code" || name === "pre" || name === "kbd") code += markup[i + 1] === "/" ? -1 : 1;
      if (code < 0) code = 0;
      inTag = true;
      continue;
    }
    if (c === "{") {
      flush(i);
      depth = 1;
      continue;
    }
    if (start < 0 && !/\s/.test(c)) start = i;
  }
  flush(i);
  return out;
}

const SKIP_DIRS = /[\\/](mock|locales)[\\/]|bindings\.ts$|i18n\.svelte\.ts$/;
let total = 0;
for (const file of files.sort()) {
  if (SKIP_DIRS.test(file)) continue;
  const src = readFileSync(file, "utf8");
  const hits = [];
  const lineOf = (i) => src.slice(0, i).split("\n").length;
  const isSvelte = file.endsWith(".svelte");
  // Markup: drop script and style blocks (keep offsets by blanking them).
  let markup = isSvelte ? src.replace(/<(script|style)[\s\S]*?<\/\1>/g, (m) => m.replace(/[^\n]/g, " ")) : "";
  if (isSvelte) {
    markup = markup.replace(/<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, " "));
    for (const [at, text] of textSegments(markup)) if (/[A-Za-z]{2}/.test(text)) hits.push([lineOf(at), "text", text]);
    for (const m of markup.matchAll(/\b(aria-label|title|placeholder|alt|label|aria-description|description|hint|text|heading|confirmLabel|cancelLabel)="([^"{]*[A-Za-z][^"{]*)"/g))
      hits.push([lineOf(m.index), m[1], m[2]]);
  }
  // Scripts (whole .ts files, the script blocks of .svelte files, and expressions in markup).
  for (const m of src.matchAll(/(["'`])((?:(?!\1)[^\\\n]|\\.)*)\1/g)) {
    const s = m[2];
    if (!/[A-Za-z]{2,}[^A-Za-z]+[A-Za-z]{2,}/.test(s)) continue; // two words at least
    if (!/^[A-Z]/.test(s) && !/\s/.test(s)) continue;
    if (/^[a-z0-9_.-]+$/.test(s) || /^(\.|\/|[a-z]+:)/.test(s)) continue; // ids, paths, urls
    if (/^(var\(|calc\(|rgba?\(|#|--)/.test(s) || /^[\w-]+(\s[\w-]+)*$/.test(s) && !/[A-Z]/.test(s) && s.split(" ").every((w) => /^[a-z0-9-]+$/.test(w)) && s.includes("-")) continue; // css classes
    const before = src.slice(Math.max(0, m.index - 40), m.index);
    if (/\b(import|from|require)\s*\(?\s*$/.test(before)) continue;
    if (/\b(console\.\w+|log\.\w+|throw new Error)\(\s*$/.test(before)) continue;
    if (/\bt(En|l)?\(\s*$/.test(before)) continue;
    if (/class(:|=)\s*$/.test(before)) continue;
    hits.push([lineOf(m.index), "string", s]);
  }
  if (!hits.length) continue;
  const seen = new Set();
  console.log(`\n${relative(".", file)}`);
  for (const [line, kind, text] of hits.sort((a, b) => a[0] - b[0])) {
    const k = `${line}:${text}`;
    if (seen.has(k)) continue;
    seen.add(k);
    total++;
    console.log(`  ${line} ${kind}: ${text.length > 110 ? text.slice(0, 107) + "..." : text}`);
  }
}
console.log(`\n${total} candidates`);

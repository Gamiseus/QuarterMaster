// Copies a fresh Vite build into dist/, writing only files whose bytes changed and removing
// files the build no longer has. The launcher's release build watches dist/ by file time, so
// rewriting identical files made every `cargo tauri build` recompile and relink the launcher.
// Usage: node scripts/sync-dist.mjs <build dir> <dist dir>
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { dirname, join, relative } from "node:path";

const [from, to] = process.argv.slice(2);
if (!from || !to) {
  console.error("usage: node scripts/sync-dist.mjs <build dir> <dist dir>");
  process.exit(2);
}

function files(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => relative(dir, join(e.parentPath, e.name)));
}

const fresh = new Set(files(from));
let written = 0;
let removed = 0;
for (const rel of fresh) {
  const src = readFileSync(join(from, rel));
  const dest = join(to, rel);
  if (existsSync(dest) && readFileSync(dest).equals(src)) continue;
  mkdirSync(dirname(dest), { recursive: true });
  writeFileSync(dest, src);
  written++;
}
for (const rel of files(to)) {
  if (!fresh.has(rel)) {
    rmSync(join(to, rel));
    removed++;
  }
}
console.log(`dist: ${written} written, ${removed} removed, ${fresh.size - written} unchanged`);

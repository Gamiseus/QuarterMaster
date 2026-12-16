// The English messages QuarterMaster's Rust crates and Lua runtimes write, as templates the
// launcher can translate (src/lib/qmtext.ts). Each template gets a key `qm.<hash of its text>`
// in en.json; a placeholder (`{}`, `{name}`, `{:?}` in Rust, a `..` value in Lua) becomes `{1}`,
// `{2}` ... in order. The Rust and Lua code keep writing English (logs, the CLI and tests read
// it); the launcher matches a message it shows against these templates and shows the
// translation with the same values.
//
// Kept out: log and panic macros, test code, the CLI crate, and text that reads as code.
// Used by scripts/locales.mjs; tests/unit/locales.test.ts checks en.json against it.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

// A string, not new URL(): under vitest's jsdom URL is jsdom's, which fileURLToPath refuses.
const SCRIPTS = dirname(fileURLToPath(import.meta.url));
const ROOT = join(SCRIPTS, "..", "..", "crates");
const RUST_CRATES = ["qm-service", "qm-manager", "qm-schema", "qm-core", "qm-launcher"];
const LUA_DIR = join(ROOT, "qm-core", "src", "patch");

/** FNV-1a, 32 bit, as 8 hex digits: a key that stays put while a message's text does. */
export function hashKey(text) {
  let h = 0x811c9dc5;
  for (const ch of new TextEncoder().encode(text)) {
    h ^= ch;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return `qm.${h.toString(16).padStart(8, "0")}`;
}

function files(dir, ext) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) {
      if (name === "tests" || name === "target") continue;
      out.push(...files(p, ext));
    } else if (name.endsWith(ext) && !/(^|_)tests?\.rs$|_tests\.rs$/.test(name)) out.push(p);
  }
  return out;
}

/** Rust source without `#[cfg(test)]` modules (brace-matched), so test strings stay out. */
function withoutTests(src) {
  let out = src;
  for (;;) {
    const m = /#\[cfg\(test\)\]\s*(?:pub\s+)?mod\s+\w+\s*\{/.exec(out);
    if (!m) return out;
    let depth = 0;
    let i = m.index + m[0].length - 1;
    for (; i < out.length; i++) {
      if (out[i] === "{") depth++;
      else if (out[i] === "}" && --depth === 0) break;
    }
    out = out.slice(0, m.index) + out.slice(i + 1);
  }
}

/** A Rust string literal's text: escapes resolved, `\` line continuations joined. */
function unescapeRust(body) {
  return body
    .replace(/\\\r?\n\s*/g, "")
    .replace(/\\(["\\nrt0'])/g, (_, c) => ({ n: "\n", r: "\r", t: "\t", "0": "\0" })[c] ?? c)
    .replace(/\\u\{([0-9a-fA-F]+)\}/g, (_, h) => String.fromCodePoint(parseInt(h, 16)));
}

/** Rust format text to a template: `{}` `{name}` `{:?}` become {1}, {2} ...; `{{` is `{`. */
function rustTemplate(text) {
  let n = 0;
  const t = text.replace(/\{\{|\}\}|\{[^{}]*\}/g, (m) => (m === "{{" ? "\u0001" : m === "}}" ? "\u0002" : `{${++n}}`));
  return { text: t.replace(/\u0001/g, "{").replace(/\u0002/g, "}"), args: n };
}

const LOG_CONTEXT = /\b(?:tracing::)?(?:trace|debug|info|warn|error|println|eprintln|print|eprint|panic|unreachable|todo|unimplemented|assert|assert_eq|assert_ne|debug_assert)!\s*\(\s*$|\.expect\(\s*$|\blog::\w+!\s*\(\s*$|\bqm_log\w*!\s*\(\s*$/;

const JOINERS = new Set(["and", "or", "of", "the", "in", "at", "to", "on", "is", "are", "by", "for", "with", "from", "not", "nor"]);

/** Whether a template reads as a message rather than code, a path or an identifier. */
export function isProse(t) {
  const plain = t.replace(/\{\d+\}/g, " ");
  const words = plain.match(/[A-Za-z][a-z']+/g) ?? [];
  // A piece with a value ("below {1}'s", "Turn off {1}") counts: a message can be built of them.
  // A number counts as a value too: "1 insertion" is a piece like "{1} insertions".
  const hasArg = /\{\d+\}|(?<![\w.])\d+(?![\w.])/.test(t);
  if (words.length < (hasArg ? 1 : 2) || plain.replace(/[^A-Za-z]/g, "").length < (hasArg ? 3 : 6)) return false;
  // Only joining words ("{1} and {2}"): would match names that hold them. Lists are split by I18n.qm.
  if (words.every((w) => JOINERS.has(w.toLowerCase()))) return false;
  // Words with a space between (or a word and a value): ids, paths and URLs have none.
  const spaced = /[A-Za-z]{2,}[,.:;!?)'"`]* +[("'`]*[A-Za-z]{2,}/;
  const spacedArg = /[A-Za-z]{2,}[,.:;!?)'"`]* +[("'`]*(?:\{\d+\}|\d+)|(?:\{\d+\}|\d+)[,.:;!?)'"`]* +[("'`]*[A-Za-z]{2,}/;
  if (!spaced.test(plain) && !(hasArg && spacedArg.test(t))) return false;
  if (/\b(local|function|then|elseif|end\)|return|require)\b[\s\S]*[=(]/.test(plain) && /[=(){}]/.test(t.replace(/\{\d+\}/g, ""))) return false;
  if (/^\s*(--|\/\/|#|\[|<|\{\d+\}\s*=|\w+\s*=\s)/.test(t)) return false;
  if (/\n\s{2,}\S/.test(t)) return false; // indented code
  if (/[;{}]\s*$/.test(t.replace(/\{\d+\}$/, "")) && /\(|=/.test(t)) return false;
  if (/^[\w./\\:-]+$/.test(t.trim())) return false;
  return true;
}

function rustMessages(out) {
  for (const crate of RUST_CRATES) {
    for (const file of files(join(ROOT, crate, "src"), ".rs")) {
      const src = withoutTests(readFileSync(file, "utf8").replace(/\r\n/g, "\n"));
      const where = relative(ROOT, file).replace(/\\/g, "/");
      // Normal string literals (raw strings are code or patterns, never messages).
      const re = /(?<![r#\w])"((?:[^"\\]|\\[\s\S])*)"/g;
      let m;
      while ((m = re.exec(src))) {
        const before = src.slice(Math.max(0, m.index - 60), m.index);
        if (LOG_CONTEXT.test(before)) continue;
        // Schema text is editor completion text, kept English (launcher-design.md, Languages).
        if (/"(?:description|markdownDescription|title)"\s*:\s*$/.test(before)) continue;
        const lineStart = src.lastIndexOf("\n", m.index) + 1;
        if (/^\s*(\/\/|\*|#\[)/.test(src.slice(lineStart, m.index))) continue;
        const text = unescapeRust(m[1]);
        const fmt = /\bformat!\s*\(\s*$|\bwrite!\s*\([^,]*,\s*$|\bwriteln!\s*\([^,]*,\s*$|\bformat_args!\s*\(\s*$/.test(before);
        const t = fmt ? rustTemplate(text) : { text, args: 0 };
        if (!fmt && /\{[^{}]*\}/.test(text) && !/\{\d+\}/.test(text)) {
          // A literal with braces is used as a format string elsewhere, or is code.
          const tt = rustTemplate(text);
          if (isProse(tt.text)) add(out, tt.text, where);
          continue;
        }
        if (isProse(t.text)) add(out, t.text, where);
      }
    }
  }
}

/** Lua: the message of each warn(...)/QM.Log.warn(...)/L.warn(...) call, `..` values as {n}. */
function luaMessages(out) {
  for (const file of files(LUA_DIR, ".lua")) {
    const src = readFileSync(file, "utf8").replace(/\r\n/g, "\n");
    const where = relative(ROOT, file).replace(/\\/g, "/");
    const re = /\b(?:QM\.Log\.warn|L\.warn|warn)\s*\(/g;
    let m;
    while ((m = re.exec(src))) {
      // The whole call, brackets matched, strings skipped.
      let i = m.index + m[0].length;
      let depth = 1;
      let q = "";
      const start = i;
      for (; i < src.length && depth > 0; i++) {
        const c = src[i];
        if (q) {
          if (c === "\\") i++;
          else if (c === q) q = "";
        } else if (c === '"' || c === "'") q = c;
        else if (c === "(" || c === "{") depth++;
        else if (c === ")" || c === "}") depth--;
      }
      const call = src.slice(start, i - 1);
      // L.warn("Area", msg, mod): the message is the second argument.
      const args = splitTop(call, ",");
      const msg = /^\s*["']/.test(args[0] ?? "") && args.length >= 2 && /L\.warn|QM\.Log\.warn/.test(m[0]) && /^\s*["'][A-Z][A-Za-z]*["']\s*$/.test(args[0])
        ? args[1]
        : args[0];
      for (const t of luaTemplates(msg ?? "")) if (isProse(t)) add(out, t, where);
    }
  }
}

/** Splits `s` at `sep` outside brackets and strings. */
function splitTop(s, sep) {
  const parts = [];
  let depth = 0;
  let q = "";
  let cur = "";
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (q) {
      cur += c;
      if (c === "\\") cur += s[++i] ?? "";
      else if (c === q) q = "";
      continue;
    }
    if (c === '"' || c === "'") q = c;
    else if ("([{".includes(c)) depth++;
    else if (")]}".includes(c)) depth--;
    if (depth === 0 && s.startsWith(sep, i)) {
      parts.push(cur);
      cur = "";
      i += sep.length - 1;
      continue;
    }
    cur += c;
  }
  parts.push(cur);
  return parts;
}

/** A Lua `..` chain as templates: literals joined, other values as {n}. Parenthesised
 *  alternatives (`(why or ("..." .. x))`) give templates of their own. */
function luaTemplates(expr) {
  const out = [];
  const parts = splitTop(expr, "..");
  let n = 0;
  let text = "";
  let literal = false;
  for (const raw of parts) {
    const p = raw.trim();
    const lit = /^(["'])((?:\\.|(?!\1).)*)\1$/s.exec(p);
    if (lit) {
      text += lit[2].replace(/\\n/g, "\n").replace(/\\(["'\\])/g, "$1");
      literal = true;
    } else {
      text += `{${++n}}`;
      // Inner alternatives: ("x" .. y) or (a or ("..."))
      const inner = /^\(([\s\S]*)\)$/.exec(p);
      if (inner) for (const alt of splitTop(inner[1], " or ")) out.push(...luaTemplates(alt));
    }
  }
  if (literal) out.unshift(text);
  return out;
}

function add(out, text, where) {
  const t = text.trim();
  if (!out.has(t)) out.set(t, where);
}

/** Every template: text -> the first file it was found in. */
export function qmMessages() {
  const out = new Map();
  rustMessages(out);
  luaMessages(out);
  return out;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const all = qmMessages();
  const byFile = {};
  for (const where of all.values()) byFile[where.split("/")[0]] = (byFile[where.split("/")[0]] ?? 0) + 1;
  console.log(all.size, byFile);
  if (process.argv.includes("--list")) for (const [t, w] of all) console.log(`${w}\t${JSON.stringify(t)}`);
}

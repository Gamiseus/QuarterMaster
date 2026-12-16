/**
 * The launcher's text in the player's language. English (`src/locales/en.json`) is built in and
 * fills any key a language lacks or leaves empty. Other languages are one JSON file each in
 * `src/locales/`, loaded when picked. How to add one: TRANSLATING.md at the repository root.
 *
 * `t("key", { name })` reads the current language, so markup that calls it follows a language change.
 * Text that leaves the machine (issue reports, copied logs) uses `tEn`, which is always English.
 */
import en from "../locales/en.json";

/** A message: plain text, or one text per plural form ("one", "other", ...) for messages with a count. */
export type Message = string | Partial<Record<Intl.LDMLPluralRule, string>>;
export type Messages = Record<string, Message>;
/** Message arguments; null and undefined show as nothing. */
export type Args = Record<string, string | number | null | undefined>;

const ENGLISH = en as Messages;
/** The pseudo-locale: English made longer and accented, for finding text left unextracted (dev and mock builds). */
export const PSEUDO = "xx";
const STORE_KEY = "qm.lang";
/** Language codes as the settings take them: "de", "pt-BR", "zh-Hans". Same rule as the service's. */
const CODE = /^[a-z]{2,3}(-[A-Za-z0-9]{2,4}){0,2}$/;
const DEV = import.meta.env.DEV || import.meta.env.VITE_MOCK === "1";

// Every language file but English (built in) and the example (an empty copy for translators).
const files = import.meta.glob<{ default: Messages }>(["../locales/*.json", "!../locales/en.json", "!../locales/example.json"]);
const loaders: Record<string, () => Promise<{ default: Messages }>> = {};
for (const [path, load] of Object.entries(files)) {
  const code = path.slice(path.lastIndexOf("/") + 1, -".json".length);
  if (CODE.test(code)) loaders[code] = load;
}

export function isLanguageCode(code: string): boolean {
  return CODE.test(code);
}

/** The shipped languages, English first, each with its name in its own language. */
export function languages(): { code: string; name: string }[] {
  const codes = ["en", ...Object.keys(loaders).sort()];
  return codes.map((code) => ({ code, name: nativeName(code) }));
}

function nativeName(code: string): string {
  try {
    const name = new Intl.DisplayNames([code], { type: "language" }).of(code) ?? code;
    return name.charAt(0).toLocaleUpperCase(code) + name.slice(1);
  } catch {
    return code;
  }
}

/** The shipped language nearest to the wanted ones (exact, then same language, then a regional form), else English. */
export function pickLanguage(wanted: readonly string[], shipped: readonly string[] = languages().map((l) => l.code)): string {
  const lower = new Map(shipped.map((c) => [c.toLowerCase(), c]));
  for (const w of wanted) {
    const exact = lower.get(w.toLowerCase());
    if (exact) return exact;
    const base = w.toLowerCase().split("-")[0];
    const same = lower.get(base) ?? shipped.find((c) => c.toLowerCase().split("-")[0] === base);
    if (same) return same;
  }
  return "en";
}

class I18n {
  /** The language shown: "en", a shipped code, or the pseudo-locale. */
  locale = $state("en");
  #messages = $state<Messages>(ENGLISH);
  #forced = false;
  #seq = 0;

  /** Before the first screen: the language used last time (no flash of English), or `?lang=` in dev and mock builds. */
  async boot(): Promise<void> {
    const param = DEV ? new URLSearchParams(location.search).get("lang") : null;
    if (param && (param === PSEUDO || CODE.test(param))) {
      this.#forced = true;
      await this.#set(param);
      return;
    }
    let last: string | null = null;
    try {
      last = localStorage.getItem(STORE_KEY);
    } catch {
      // Storage can be unavailable; English until the settings arrive.
    }
    if (last && CODE.test(last)) await this.#set(last);
  }

  /** Applies the language setting: a code, or "" to follow Windows. */
  async apply(setting: string): Promise<void> {
    if (this.#forced) return;
    const wanted = setting ? [setting] : [...(navigator.languages ?? [navigator.language])];
    await this.#set(pickLanguage(wanted));
  }

  async #set(code: string): Promise<void> {
    const seq = ++this.#seq;
    let messages = ENGLISH;
    if (code === PSEUDO && DEV) messages = pseudo(ENGLISH);
    else if (loaders[code]) {
      try {
        messages = (await loaders[code]()).default;
      } catch {
        code = "en";
      }
    } else code = "en";
    if (seq !== this.#seq) return;
    this.#messages = messages;
    this.locale = code;
    document.documentElement.lang = code === PSEUDO ? "en" : code;
    try {
      localStorage.setItem(STORE_KEY, code === PSEUDO ? "en" : code);
    } catch {
      // Only a cache.
    }
  }

  /** The text for a key in the current language, English where the language has none. */
  t(key: string, args?: Args): string {
    const own = this.#messages[key];
    const msg = present(own) ? own : ENGLISH[key];
    const locale = this.locale === PSEUDO || !present(own) ? "en" : this.locale;
    if (msg === undefined) return DEV ? `[missing: ${key}]` : key;
    return format(msg, locale, args);
  }

  /**
   * A message QuarterMaster's Rust code or Lua runtimes wrote (an error, a check, a warning), in
   * the current language: matched against the English templates (`qm.*` keys, made by
   * scripts/qm-messages.mjs), its values put back, and those values translated in turn when they
   * are messages too. Text that matches no template is returned as it is. Display only: code
   * that tests a message's words keeps the English one.
   */
  qm<T extends string | null | undefined>(text: T): T {
    if (!text || this.locale === "en") return text;
    return this.#qmText(text as string) as T;
  }

  #qmCache = new Map<string, string>();
  #qmCacheFor: Messages | null = null;

  #qmText(text: string): string {
    if (this.#qmCacheFor !== this.#messages) {
      this.#qmCache.clear();
      this.#qmCacheFor = this.#messages;
    }
    const hit = this.#qmCache.get(text);
    if (hit !== undefined) return hit;
    let out = text;
    const found = matchTemplate(text);
    if (found) {
      const args: Args = {};
      found.values.forEach((v, i) => (args[String(i + 1)] = this.#qmText(v)));
      out = this.t(found.key, args);
    } else if (text.includes("\n")) {
      out = text.split("\n").map((line) => this.#qmText(line)).join("\n");
    } else {
      // "example_mod: faction.toml: <message>": the part after a leading name or file.
      const cut = text.indexOf(": ");
      if (cut > 0) out = text.slice(0, cut + 2) + this.#qmText(text.slice(cut + 2));
      // "3 insertions and 1 changed line": a list of messages, joined the language's way. Left as
      // it is when no item is a message (a name such as "Guns and Glory").
      if (out === text && / and /.test(text)) {
        const items = text.split(/, | and /);
        const done = items.map((item) => this.#qmText(item));
        if (done.some((d, i) => d !== items[i])) out = listFormat(this.locale, done);
      }
    }
    if (this.#qmCache.size > 5000) this.#qmCache.clear();
    this.#qmCache.set(text, out);
    return out;
  }

  /** Whether a key has text in the current language or in English. */
  has(key: string): boolean {
    return present(this.#messages[key]) || present(ENGLISH[key]);
  }

  /** A locale for dates and numbers: the language shown, or `english` (the format the screen used before) while it is English. */
  formatLocale(english: string | undefined): string | undefined {
    return this.locale === "en" || this.locale === PSEUDO ? english : this.locale;
  }
}

function listFormat(locale: string, items: string[]): string {
  try {
    return new Intl.ListFormat(locale === PSEUDO ? "en" : locale, { type: "conjunction" }).format(items);
  } catch {
    return items.join(", ");
  }
}

interface Template {
  key: string;
  re: RegExp;
  /** The longest stretch of fixed text: a quick test before the pattern. */
  anchor: string;
  /** How much of the template is fixed text: the most wins when several match. */
  fixed: number;
}
let templates: Template[] | null = null;

/** The `qm.*` template a QuarterMaster message was made from, and its values in order. */
export function matchTemplate(text: string): { key: string; values: string[] } | null {
  if (!templates) {
    templates = [];
    for (const [key, msg] of Object.entries(ENGLISH)) {
      if (!key.startsWith("qm.") || typeof msg !== "string") continue;
      const parts = msg.split(/\{\d+\}/);
      const escaped = parts.map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
      templates.push({
        key,
        re: new RegExp(`^${escaped.join("([\\s\\S]*?)")}$`),
        anchor: parts.reduce((a, b) => (b.length > a.length ? b : a), ""),
        fixed: parts.join("").length,
      });
    }
    templates.sort((a, b) => b.fixed - a.fixed);
  }
  for (const tp of templates) {
    if (!text.includes(tp.anchor)) continue;
    const m = tp.re.exec(text);
    if (m) return { key: tp.key, values: m.slice(1) };
  }
  return null;
}

function present(m: Message | undefined): m is Message {
  if (m === undefined) return false;
  if (typeof m === "string") return m !== "";
  return Object.values(m).some((v) => v);
}

/** Fills `{name}` arguments, and picks the plural form by `args.count`. */
export function format(msg: Message, locale: string, args?: Args): string {
  let text: string;
  if (typeof msg === "string") text = msg;
  else {
    const count = Number(args?.count ?? 0);
    const form = new Intl.PluralRules(locale).select(count);
    text = msg[form] || msg.other || Object.values(msg).find((v) => v) || "";
  }
  if (!args) return text;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => (name in args ? String(args[name] ?? "") : whole));
}

const ACCENTS: Record<string, string> = {
  a: "á", e: "é", i: "í", o: "ö", u: "ü", c: "ç", n: "ñ", s: "š", y: "ý", z: "ž",
  A: "Å", E: "É", I: "Î", O: "Ø", U: "Ü", C: "Ç", N: "Ñ", S: "Š", Y: "Ý", Z: "Ž",
};

/** English made about a third longer and accented, `{args}` kept: what a longer language would do to the layout. */
export function pseudo(messages: Messages): Messages {
  const one = (s: string) => {
    if (!s) return s;
    const parts = s.split(/(\{\w+\})/);
    const body = parts.map((p) => (p.startsWith("{") ? p : p.replace(/[A-Za-z]/g, (ch) => ACCENTS[ch] ?? ch))).join("");
    return `[${body}${"~".repeat(Math.ceil(s.length / 3))}]`;
  };
  const out: Messages = {};
  for (const [k, v] of Object.entries(messages)) {
    out[k] = typeof v === "string" ? one(v) : Object.fromEntries(Object.entries(v).map(([f, s]) => [f, one(s ?? "")]));
  }
  return out;
}

export const i18n = new I18n();

/** The text for a key in the player's language. */
export function t(key: string, args?: Args): string {
  return i18n.t(key, args);
}

/** A message from QuarterMaster's Rust code or Lua runtimes, in the player's language (`I18n.qm`). */
export function qm<T extends string | null | undefined>(text: T): T {
  return i18n.qm(text);
}

/** The English text for a key: for anything that leaves the machine (reports, copied logs). */
export function tEn(key: string, args?: Args): string {
  const msg = ENGLISH[key];
  if (msg === undefined) return key;
  return format(msg, "en", args);
}

import type { EngineText } from "../bindings";

const KEY = "qm.engine.mods";
/** Mods remembered; the ones opened longest ago go first. */
const MAX_MODS = 30;
/** Unsaved texts longer than this in all are not kept: the storage has little room. */
const MAX_TEXTS = 2_000_000;

/** How a mod stood when it was last open. */
export interface Session {
  /** When it was last open. */
  at: number;
  files: string[];
  active: string | null;
  view: string;
  tools: string[];
  picked: string | null;
  /** Files with edits that were not saved, and what was on disk when they were made. */
  unsaved: (EngineText & { hash: string })[];
}

/** What was open in each workspace mod, remembered on this computer: a mod opens as it was left,
 * with the edits a crash would have taken. */
class SessionStore {
  #all: Record<string, Session> = {};
  /** The row picked in the Outline now. */
  picked: string | null = null;
  /** When each mod was last open, by its folder. */
  opened = $state.raw<Record<string, number>>({});

  constructor() {
    try {
      this.#all = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, Session>;
    } catch {
      // Unreadable or blocked: every mod opens at its first file.
    }
    this.#list();
  }

  of(folder: string): Session | null {
    return this.#all[folder] ?? null;
  }

  keep(folder: string, s: Omit<Session, "at">): void {
    const room = s.unsaved.reduce((n, u) => n + u.text.length, 0) <= MAX_TEXTS;
    this.#all[folder] = { ...s, unsaved: room ? s.unsaved : [], at: Date.now() };
    const old = Object.keys(this.#all).sort((a, b) => this.#all[b].at - this.#all[a].at);
    for (const f of old.slice(MAX_MODS)) delete this.#all[f];
    this.#list();
    try {
      localStorage.setItem(KEY, JSON.stringify(this.#all));
    } catch {
      // Storage can be blocked or full; it then lasts for this session only.
    }
  }

  #list(): void {
    this.opened = Object.fromEntries(Object.entries(this.#all).map(([f, s]) => [f, s.at]));
  }
}

export const sessions = new SessionStore();

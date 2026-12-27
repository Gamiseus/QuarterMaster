import { call, errorText } from "../api";
import { commands } from "../bindings";
import { t } from "../i18n.svelte";
import { game } from "./game.svelte";
import { toasts } from "./toasts.svelte";

/** What was run in the test, and what came of it. */
export interface LiveLine {
  seq: number;
  code: string;
  /** Null while the game has not answered. */
  ok: boolean | null;
  text: string;
  /** Not Lua: what QM Engine did, in words. */
  said?: true;
}

const MAX = 100;
const LOOK_MS = 500;

/** The test that runs: whether it listens, and what it is asked. */
class LiveStore {
  /** The game is loaded and runs what it is handed. */
  ready = $state(false);
  lines = $state<LiveLine[]>([]);
  /** What was typed, for Up and Down; it outlives the test. */
  typed: string[] = [];
  /** Lua to run once, when the test's battle begins. */
  first = "";
  #seq = 0;
  #looking: ReturnType<typeof setTimeout> | undefined;

  /** Asks now and again until the test listens, and after that until it ends. */
  look(): void {
    clearTimeout(this.#looking);
    if (!game.isBusy) {
      this.ready = false;
      return;
    }
    const again = () => {
      this.#looking = setTimeout(() => this.look(), LOOK_MS);
    };
    if (this.ready || !game.isRunning) return again();
    call(commands.engineLiveReady())
      .then((on) => {
        this.ready = on;
        const code = this.first;
        this.first = "";
        if (on && code.trim()) void this.#begin(code).catch(() => {});
        else if (!on) this.first = code;
      })
      .catch(() => {})
      .finally(again);
  }

  /** Waits for a battle with somebody in it, however long the menus take. */
  async #begin(code: string): Promise<void> {
    while (game.isRunning) {
      const got = await call(commands.engineLiveRun("player.gameState == 0 and me() ~= nil"), { expect: ["invalid_input", "internal"] }).catch(() => null);
      if (got?.ok && got.text.trim() === "true") return void (await this.run(code, false));
      await new Promise((r) => setTimeout(r, 1000));
    }
  }

  /** Hands the test what changed in the mod's tables; `quiet`: says nothing when that is nothing. */
  async send(folder: string, quiet: boolean): Promise<void> {
    const got = await call(commands.engineLiveSend(folder), quiet ? { expect: ["invalid_input", "internal"] } : {});
    if (got.done.length === 0) {
      if (!quiet) toasts.info(t("modengine.live.nothing_new"));
      return;
    }
    const text = [t("modengine.live.sent_text", { tables: got.done.join(", ") }), ...(got.stays.length > 0 ? [t("modengine.live.stays", { list: got.stays.join(", ") })] : []), ...got.warnings].join("\n");
    this.lines = [...this.lines.slice(1 - MAX), { seq: ++this.#seq, code: t("modengine.live.sent"), ok: true, text, said: true }];
    toasts.info(t("modengine.live.sent_short", { tables: got.done.join(", ") }));
  }

  /** Runs Lua in the test; what it gives is in the list, and returned. */
  async run(code: string, typed = true): Promise<LiveLine | null> {
    const text = code.trim();
    if (!text) return null;
    if (typed && this.typed.at(-1) !== text) this.typed = [...this.typed.slice(-MAX), text];
    const seq = ++this.#seq;
    this.lines = [...this.lines.slice(1 - MAX), { seq, code: text, ok: null, text: "" }];
    const line = () => this.lines.find((l) => l.seq === seq) ?? null;
    let got: { ok: boolean; text: string };
    try {
      got = await call(commands.engineLiveRun(text), { expect: ["invalid_input", "internal"] });
    } catch (e) {
      got = { ok: false, text: errorText(e) };
    }
    const at = line();
    if (at) Object.assign(at, got);
    return at;
  }

  /** Ends the test as its player would, and waits until the game is gone. False when it stays. */
  async end(): Promise<boolean> {
    await call(commands.engineTestStop());
    for (let i = 0; i < 120 && game.isBusy; i++) await new Promise((r) => setTimeout(r, 250));
    return !game.isBusy;
  }

  clear(): void {
    this.lines = [];
  }
}

export const live = new LiveStore();

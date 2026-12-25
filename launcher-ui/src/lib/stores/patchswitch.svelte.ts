import { call } from "../api";
import { commands, type PatchDetail } from "../bindings";
import { t } from "../i18n.svelte";
import { dependentsToDisable, requirementsToEnable } from "../patches/cascade";
import { profiles } from "./profiles.svelte";

interface Step {
  ids: string[];
  enabled: boolean;
  name: string;
  profile: string | undefined;
}

/** A switch that waits for an answer: other patches need the one that goes off, or are needed by it. */
export interface SwitchQuestion extends Step {
  others: PatchDetail[];
}

/**
 * Turns patches on and off in the active profile, the same way from every place that has a switch:
 * it asks first when other patches would have to change too, and keeps the changes for Undo.
 */
class PatchSwitch {
  /** What the switches show until the new patch data is in. */
  #shown = $state<Record<string, boolean>>({});
  #past = $state<Step[]>([]);
  #future = $state<Step[]>([]);
  #queue: Promise<unknown> = Promise.resolve();
  question = $state<SwitchQuestion | null>(null);
  #asking = $state(false);
  /** Lets the queue go on once the question is answered or closed. */
  #closed: (() => void) | null = null;
  /** Writes under way. */
  writing = $state(0);

  get asking(): boolean {
    return this.#asking;
  }

  set asking(open: boolean) {
    this.#asking = open;
    if (open) return;
    this.#closed?.();
    this.#closed = null;
  }

  /** Whether patch `id` shows as on; `on` is what the data says. */
  isOn(id: string, on: boolean): boolean {
    return this.#shown[id] ?? on;
  }

  /** Turns `ids` on or off; `name` is the patch, or the mod when it is all of its patches. */
  set(ids: string[], name: string, enabled: boolean): Promise<void> {
    if (ids.length === 0) return Promise.resolve();
    this.#show(ids, enabled);
    return this.#next(async () => {
      const fetch = (id: string) => call(commands.patchDetail(id), { expect: ["not_found", "conflict"] }).catch(() => undefined);
      const step = { ids, enabled, name, profile: this.#profile };
      const others = await (enabled ? requirementsToEnable(ids, fetch) : dependentsToDisable(ids, fetch));
      if (others.length === 0) return this.#write(step);
      this.#unshow(ids);
      this.question = { ...step, others };
      this.asking = true;
      // The next switch waits, so its question cannot take this one's place.
      await new Promise<void>((closed) => (this.#closed = closed));
    });
  }

  /** The answer to `question`: with the other patches, or (turning on) without them. */
  answer(withOthers: boolean): Promise<void> {
    const q = this.question;
    if (!q) return Promise.resolve();
    const { others, ...step } = q;
    return this.#write({ ...step, ids: withOthers ? [...q.ids, ...others.map((d) => d.patch_id)] : q.ids });
  }

  get undoName(): string | null {
    return this.#name(this.#past);
  }

  get redoName(): string | null {
    return this.#name(this.#future);
  }

  undo(): Promise<void> {
    return this.#move(false);
  }

  redo(): Promise<void> {
    return this.#move(true);
  }

  /** The new patch data is in: the switches follow it again. */
  settle(): void {
    if (this.writing === 0) this.#shown = {};
  }

  get #profile(): string | undefined {
    return profiles.activeSummary?.id;
  }

  #name(steps: Step[]): string | null {
    const s = steps.at(-1);
    if (!s || s.profile !== this.#profile) return null;
    return s.enabled ? t("mods.undo.enabled", { name: s.name }) : t("mods.undo.disabled", { name: s.name });
  }

  #move(again: boolean): Promise<void> {
    return this.#next(async () => {
      const [from, to] = again ? [this.#future, this.#past] : [this.#past, this.#future];
      const step = from.at(-1);
      if (!step || step.profile !== this.#profile) return;
      await this.#send(step.ids, again ? step.enabled : !step.enabled);
      from.pop();
      to.push(step);
    });
  }

  async #write(step: Step): Promise<void> {
    await this.#send(step.ids, step.enabled);
    this.#past.push(step);
    this.#future = [];
  }

  async #send(ids: string[], enabled: boolean): Promise<void> {
    this.#show(ids, enabled);
    this.writing++;
    try {
      await call(commands.patchSetEnabledMany(ids, enabled));
    } catch (e) {
      this.#unshow(ids);
      throw e;
    } finally {
      this.writing--;
    }
  }

  /** One change after another, so a quick second click works on the result of the first. */
  #next(run: () => Promise<void>): Promise<void> {
    // call() showed what went wrong.
    const done = this.#queue.then(run).catch(() => {});
    this.#queue = done;
    return done;
  }

  #show(ids: string[], enabled: boolean): void {
    this.#shown = { ...this.#shown, ...Object.fromEntries(ids.map((id) => [id, enabled])) };
  }

  #unshow(ids: string[]): void {
    this.#shown = Object.fromEntries(Object.entries(this.#shown).filter(([id]) => !ids.includes(id)));
  }
}

export const patchSwitch = new PatchSwitch();

/** Ctrl+Z and Ctrl+Y (or Ctrl+Shift+Z) for the switches; true when the key was one of them. */
export function patchUndoKey(e: KeyboardEvent): boolean {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return false;
  const key = e.key.toLowerCase();
  const undo = key === "z" && !e.shiftKey;
  if (!undo && key !== "y" && key !== "z") return false;
  e.preventDefault();
  void (undo ? patchSwitch.undo() : patchSwitch.redo());
  return true;
}

import type { ConfigValue } from "../bindings";
import { profiles } from "./profiles.svelte";

type Values = Partial<Record<string, ConfigValue>>;

/**
 * Changes to mods' options that are not saved yet, kept while another tab, mod or page is open.
 * Each profile has option values of its own, so its changes are kept apart too.
 */
class OptionDraftsStore {
  #drafts = $state<Record<string, Values>>({});

  #key(modId: string): string {
    return `${profiles.activeSummary?.id ?? ""}/${modId}`;
  }

  get(modId: string): Values {
    return this.#drafts[this.#key(modId)] ?? {};
  }

  has(modId: string): boolean {
    return this.#key(modId) in this.#drafts;
  }

  /** Replaces the changes of a mod; none forgets them. */
  set(modId: string, values: Values): void {
    if (Object.keys(values).length > 0) this.#drafts[this.#key(modId)] = values;
    else delete this.#drafts[this.#key(modId)];
  }
}

export const optionDrafts = new OptionDraftsStore();

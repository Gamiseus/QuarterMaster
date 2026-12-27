import type { PatchExecutionRecord, PatchState } from "../bindings";
import { t } from "../i18n.svelte";
import { isShadowed } from "./explain";

export type StateBadge = { label: string; tone: "ok" | "warn" | "danger" | "neutral" };

/** A patch's state, in a word. */
export function stateBadge(state: PatchState): StateBadge {
  switch (state) {
    case "applied":
      return { label: t("mods.common.state_applied"), tone: "neutral" };
    case "broken":
      return { label: t("mods.common.state_broken"), tone: "danger" };
    case "disabled":
      return { label: t("mods.common.state_disabled"), tone: "neutral" };
    case "skipped":
      return { label: t("mods.common.state_skipped"), tone: "neutral" };
    case "not_run":
      return { label: t("mods.common.state_not_run"), tone: "warn" };
  }
}

/** What one file's record says a patch did there. */
export function recordState(r: PatchExecutionRecord): PatchState {
  if (r.status === "skipped_disabled") return "disabled";
  // A module replaces the file, so the game never runs its patches.
  if (isShadowed(r)) return "not_run";
  if (r.status === "applied") return "applied";
  return r.status === "skipped_by_policy" ? "skipped" : "broken";
}

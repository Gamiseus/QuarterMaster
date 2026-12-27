import { call } from "../../lib/api";
import { commands } from "../../lib/bindings";
import { t } from "../../lib/i18n.svelte";
import type { FixAction } from "../../lib/modlist/fixes";
import { loadOrder } from "../../lib/stores/loadorder.svelte";
import { mods } from "../../lib/stores/mods.svelte";
import { profiles } from "../../lib/stores/profiles.svelte";
import type { ToastAction } from "../../lib/stores/toasts.svelte";
import { updates } from "../../lib/stores/updates.svelte";
import { modList } from "./modlist-controller.svelte";
import { modsView, openBrowse, openMod } from "./mods-view.svelte";

/**
 * Runs a one-click fix. Enable and disable go through the mod list controller, so they are undoable
 * and run through `loadOrder.whileChanging`. Rejects when the change was refused (already reported).
 */
export async function runFix(action: FixAction): Promise<void> {
  switch (action.kind) {
    case "enable":
    case "disable": {
      // The controller only knows the mods while the Mods screen has synced it; sync from the stores first.
      if (mods.list.status === "ready" && profiles.active) {
        modList.sync($state.snapshot(mods.list.data), $state.snapshot(profiles.active));
      }
      await modList.setEnabled(action.ids, action.kind === "enable");
      return;
    }
    case "update":
      await updates.install(action.modId);
      return;
    case "browse":
      openBrowse(action.text);
      return;
    case "open":
      openMod(action.modId, action.tab);
      return;
  }
}

/** After an install (`output`: the job's mod ids): the first mod is picked on the Mods page, and the notice can turn on the ones that are off. */
export function showInstalled(output: string | null): ToastAction[] {
  const ids = (output ?? "").split(", ").filter(Boolean);
  if (ids.length === 0) return [];
  modsView.asked = { id: ids[0], page: false };
  const off = ids.filter((id) => !profiles.active?.enabled_mods.includes(id));
  if (off.length === 0 || modList.blocked !== null) return [];
  // Straight to the service: the list may not have the new mods yet.
  const enable = () => loadOrder.whileChanging(() => call(commands.modsSetEnabled(off, true))).catch(() => {});
  return [{ label: t("common.enable"), run: () => void enable() }];
}

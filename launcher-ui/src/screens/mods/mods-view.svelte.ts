import type { FilterChip } from "../../lib/modlist/filter";
import { app, type Page } from "../../lib/stores/app.svelte";
import { openConflicts } from "../../lib/patches/explain";
import { catalog } from "../../lib/stores/catalog.svelte";
import { loadOrder } from "../../lib/stores/loadorder.svelte";
import { patchView } from "../../lib/stores/patchview.svelte";
import { selection } from "../../lib/stores/selection.svelte";

/** Which tab of a mod is showing; other screens jump here through `openBrowse` / `openMod`. */
export const modsView = $state({
  detailTab: "overview",
  /** Filter chips the list of mods applies once on its next render, then clears. */
  showChips: null as FilterChip[] | null,
  /** The Add mod dialog is open. */
  adding: false,
  /** The mod the list picks and brings into view once it has it, then clears; `page`: its page opens too where that lies over the list. */
  asked: null as { id: string; page: boolean } | null,
});

/** The page changes once QM Engine has no unsaved edits left. */
function show(page: Page): void {
  app.goTo(page);
}

/** Opens Browse, optionally searching for `text`. */
export function openBrowse(text?: string): void {
  show("browse");
  if (text !== undefined) catalog.setText(text, true);
}

/** Opens Mods with `id` selected and its detail panel on `tab`. */
export function openMod(id: string, tab: string): void {
  show("mods");
  selection.selected = new Set([id]);
  selection.focused = id;
  modsView.detailTab = tab;
  modsView.asked = { id, page: true };
}

/** Opens Mods showing only mods with updates. */
export function openUpdates(): void {
  show("mods");
  modsView.showChips = ["updates"];
}

/** Opens Patches with `patchId` and the first file it changes selected. */
export function openPatch(patchId: string): void {
  show("patches");
  void patchView.openPatch(patchId);
}

/** The conflict `openConflict` showed last. */
let shown: string | null = null;

/** Opens Patches at a conflict: the first in the order of the files, then the next one each time. */
export function openConflict(): void {
  const again = app.page === "patches" && patchView.view === "changes";
  show("patches");
  const sim = loadOrder.simulation;
  if (sim.status !== "ready") return;
  const files = sim.data.file_stats.map((s) => s.target_file);
  // One with no file to show stands in the notes over every view.
  const list = openConflicts(sim.data)
    .filter((c) => files.includes(c.target_file))
    .sort((a, b) => files.indexOf(a.target_file) - files.indexOf(b.target_file));
  patchView.view = "changes";
  if (list.length === 0) return;
  const c = list[again ? (list.findIndex((x) => x.id === shown) + 1) % list.length : 0];
  shown = c.id;
  patchView.selectFile(c.target_file);
  if (c.patch_a_id) patchView.selectPatch(c.patch_a_id);
  patchView.asked = true;
}

/** Opens Patches as it was. */
export function openPatches(): void {
  show("patches");
}

/** Opens Patches on `file`'s patch order. */
export function openPatchOrder(file: string): void {
  show("patches");
  patchView.selectFile(file);
  patchView.view = "order";
  patchView.orderScope = "file";
}

/** Opens Patches on the Fixes view. */
export function openFixes(): void {
  show("patches");
  patchView.view = "fixes";
}

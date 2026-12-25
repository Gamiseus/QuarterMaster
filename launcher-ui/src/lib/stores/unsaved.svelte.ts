import { t } from "../i18n.svelte";
import { engine, isDirty, type PluginTab, type Tool } from "./engine.svelte";
import { mapEdits } from "./mapedits.svelte";
import { plugins } from "./plugins.svelte";
import { sprites } from "./sprites.svelte";
import { structures } from "./structures.svelte";
import { studio } from "./studio.svelte";
import { vehicleEdits } from "./vehicles.svelte";

/** Work that is not in its file yet, as it is called, with the view that has it (null: a file's text). */
export function unsavedWork(): { name: string; view: Tool | PluginTab | null }[] {
  return [
    ...engine.files.filter(isDirty).map((f) => ({ name: f.path, view: null })),
    ...(studio.dirty && studio.draft ? [{ name: t("modengine.unsaved_dialog.patch", { name: studio.draft.name || studio.draft.id || t("modengine.unsaved_dialog.being_written") }), view: "studio" as const }] : []),
    ...(sprites.dirty ? [{ name: t("modengine.unsaved_dialog.sprite", { name: sprites.mine?.item.name ?? t("modengine.unsaved_dialog.your_sprite") }), view: "sprites" as const }] : []),
    ...(structures.dirty ? [{ name: t("modengine.unsaved_dialog.structure", { name: structures.opened?.key ?? t("modengine.unsaved_dialog.a_structure") }), view: "structures" as const }] : []),
    ...(vehicleEdits.dirty ? [{ name: t("modengine.unsaved_dialog.vehicle", { name: vehicleEdits.tag }), view: "vehicles" as const }] : []),
    ...(mapEdits.dirty ? [{ name: t("modengine.unsaved_dialog.map_type", { name: mapEdits.key }), view: "maps" as const }] : []),
    ...plugins.dirty.map((id) => ({ name: plugins.live[id]?.state.title || (plugins.info(id)?.name ?? id), view: `plugin:${id}` as const })),
  ];
}

// Why a group's pieces found no room, in words (the generator's reason: mapgroups_runtime.lua's G.WHY).
import { t } from "../../../lib/i18n.svelte";

export function whyText(why: string): string {
  switch (why) {
    case "edge":
      return t("modengine.maps_view.why_edge");
    case "rules":
      return t("modengine.maps_view.why_rules");
    case "spacing":
      return t("modengine.maps_view.why_spacing");
    case "time":
      return t("modengine.maps_view.why_time");
    default:
      return t("modengine.maps_view.why_room");
  }
}

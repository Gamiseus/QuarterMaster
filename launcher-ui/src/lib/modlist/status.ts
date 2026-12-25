import type { FactionHeader, ModPatchStatus, ModSummary, SimulationOverview, UpdatesReport } from "../bindings";
import { t } from "../i18n.svelte";

export type ModStatus = {
  patches: number;
  /** Broken patches; null while the mod's patch states are unknown (not loaded yet, or the load failed). */
  broken: number | null;
  conflicts: number;
  updateAvailable: boolean;
};

export function assembleStatus(
  mods: ModSummary[],
  sim: SimulationOverview | null,
  updates: UpdatesReport | null,
  patchStates?: Map<string, ModPatchStatus[]>,
): Map<string, ModStatus> {
  const conflicts = new Map<string, number>();
  const dismissed = new Set(sim?.dismissed_conflicts ?? []);
  for (const c of sim?.conflicts ?? []) {
    // Info notes are not conflicts, and a dismissed conflict no longer counts.
    if (c.severity === "info" || dismissed.has(c.id)) continue;
    conflicts.set(c.mod_a_id, (conflicts.get(c.mod_a_id) ?? 0) + 1);
    if (c.mod_b_id !== null && c.mod_b_id !== c.mod_a_id) {
      conflicts.set(c.mod_b_id, (conflicts.get(c.mod_b_id) ?? 0) + 1);
    }
  }
  const updatable = new Set(
    (updates?.mods ?? []).filter((u) => u.update_available).map((u) => u.mod_id),
  );
  const result = new Map<string, ModStatus>();
  for (const mod of mods) {
    const states = patchStates?.get(mod.id);
    result.set(mod.id, {
      patches: mod.patch_count,
      broken: states ? states.filter((p) => p.state === "broken").length : mod.patch_count === 0 ? 0 : null,
      conflicts: conflicts.get(mod.id) ?? 0,
      updateAvailable: updatable.has(mod.id),
    });
  }
  return result;
}

export type BadgeTone = "ok" | "warn" | "danger" | "info" | "neutral" | "accent";

/** "the Allies", "the Germans", or both: the sides a faction mod takes over. */
export function factionSide(faction: FactionHeader): string {
  if (faction.other) return t("status.side_both");
  return faction.replaces === "allied" ? t("status.side_allies") : t("status.side_germans");
}

/** What is wrong with a mod, in words, worst first; a mod that is off makes no claim either way. */
export function modStates(status: ModStatus | undefined, enabled: boolean): { kind: "broken" | "conflicts"; tone: BadgeTone; text: string; hint: string }[] {
  if (!status || !enabled) return [];
  return [
    ...(status.broken ? [{ kind: "broken" as const, tone: "danger" as const, text: t("mods.file_list.broken", { count: status.broken }), hint: t("status.hint_broken") }] : []),
    ...(status.conflicts ? [{ kind: "conflicts" as const, tone: "warn" as const, text: t("components.health_summary.conflicts", { count: status.conflicts }), hint: t("status.hint_conflicts") }] : []),
  ];
}

/** What a mod changes. An asset-only mod's one patch is the autoloader's, and a faction mod's
 * patches are QuarterMaster's own: those say what the mod is instead. */
export function modChanges(mod: ModSummary): string {
  if (mod.kind === "assets") return t("mods.common.assets_only");
  if (mod.kind === "faction" && mod.faction) return t("status.replaces", { side: factionSide(mod.faction) });
  return mod.patch_count > 0 ? t("status.patches", { count: mod.patch_count }) : "";
}

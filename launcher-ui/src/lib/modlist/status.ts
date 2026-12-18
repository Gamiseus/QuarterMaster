import type { FactionHeader, ModKind, ModPatchStatus, ModSummary, SimulationOverview, UpdatesReport } from "../bindings";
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

/** The status badges a mod row shows, most important first. */
export function rowBadges(
  status: ModStatus,
  enabled: boolean,
  kind: ModKind = "managed",
  faction: FactionHeader | null = null,
): { tone: BadgeTone; text: string }[] {
  // An asset-only mod's one patch is the autoloader's, and a faction mod's patches are
  // QuarterMaster's own; name what the mod is instead.
  const patches =
    kind === "assets"
      ? t("mods.common.assets_only")
      : kind === "faction" && faction
        ? t("status.replaces", { side: factionSide(faction) })
        : hinted(t("status.patches", { count: status.patches }), "status.hint_patches");
  const out: { tone: BadgeTone; text: string }[] = [];
  if (!enabled) {
    // Nothing of a disabled mod is applied: no health claim either way.
    out.push({ tone: "neutral", text: patches });
  } else {
    if (status.broken !== null && status.broken > 0) out.push({ tone: "danger", text: hinted(t("mods.file_list.broken", { count: status.broken }), "status.hint_broken") });
    if (status.conflicts > 0) out.push({ tone: "warn", text: hinted(t("components.health_summary.conflicts", { count: status.conflicts }), "status.hint_conflicts") });
    // Unknown patch states make no health claim until they load.
    if (status.broken === null && status.conflicts === 0) out.push({ tone: "neutral", text: patches });
    else if (status.broken === 0 && status.conflicts === 0) out.push({ tone: "ok", text: patches });
  }
  if (status.updateAvailable) out.push({ tone: "accent", text: hinted(t("status.update"), "status.hint_update") });
  return out;
}

/** What a row badge means, for its tooltip. Badges that say it all (a patch count) have none. */
export function badgeHint(text: string): string | undefined {
  const key = HINTS.get(text);
  return key ? t(key) : undefined;
}

/** Badge text to its tooltip's key, filled as rowBadges makes them (a badge's text is the same for the same count). */
const HINTS = new Map<string, string>();
function hinted(text: string, key: string): string {
  HINTS.set(text, key);
  return text;
}

/** Rows show at most this many badges; the rest fold into a "+N" badge. */
export const MAX_ROW_BADGES = 2;

/** From this text size up, rows show one badge (plus "+N") so the mod name keeps its room. */
export const ONE_BADGE_SCALE = 1.375;

export function maxRowBadges(textScale: number): number {
  return textScale >= ONE_BADGE_SCALE ? 1 : MAX_ROW_BADGES;
}

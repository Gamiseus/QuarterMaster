import type { LeftoverFields } from "../bindings";
import { t } from "../i18n.svelte";

/** The line under a slot's name when its save holds values of mods no profile on it loads. */
export function leftoverNote(l: LeftoverFields): string {
  const n = l.fields.length;
  const values = t("leftover.values", { count: n });
  return l.mods.length === 1 ? t("leftover.note_one", { values, mods: l.mods.join(", ") }) : t("leftover.note_many", { values, mods: l.mods.join(", ") });
}

export interface LeftoverRow {
  field: string;
  /** The mods the save's stamp lists for the field. */
  mods: string[];
  /** False when more than one mod wrote it: Clean up never removes those. */
  cleanable: boolean;
}

/** One row per leftover value, the removable ones first. */
export function leftoverRows(l: LeftoverFields): LeftoverRow[] {
  const rows = l.fields.map((field) => ({
    field,
    mods: l.owners?.[field] ?? [],
    cleanable: l.cleanable.includes(field),
  }));
  return [...rows.filter((r) => r.cleanable), ...rows.filter((r) => !r.cleanable)];
}

/** The toast after a clean up. */
export function cleanedText(removed: number, slotName: string): string {
  return t("leftover.cleaned", { values: t("leftover.values", { count: removed }), slot: slotName });
}

import type { ModSummary } from "../bindings";
import type { OrderRow } from "./order";
import type { ModStatus } from "./status";

export type FilterChip = "enabled" | "disabled" | "conflicts" | "updates";

/** Text matches name or id (case-insensitive); chips AND together; separators always stay. */
export function filterRows(
  rows: OrderRow[],
  mods: Map<string, ModSummary>,
  status: Map<string, ModStatus>,
  text: string,
  chips: Set<FilterChip>,
): OrderRow[] {
  const needle = text.trim().toLowerCase();
  return rows.filter((row) => {
    if (row.kind === "separator") return true;
    const mod = mods.get(row.id);
    if (needle) {
      const hay = `${mod?.name ?? ""}\n${row.id}`.toLowerCase();
      if (!hay.includes(needle)) return false;
    }
    if (chips.size === 0) return true;
    const st = status.get(row.id);
    if (chips.has("enabled") && !mod?.enabled) return false;
    if (chips.has("disabled") && (mod === undefined || mod.enabled)) return false;
    if (chips.has("conflicts") && !((st?.conflicts ?? 0) > 0)) return false;
    if (chips.has("updates") && !st?.updateAvailable) return false;
    return true;
  });
}

export type SortColumn = "name" | "author" | "category" | "changes" | "version";

/** Only the mods, by a column; equal ones keep the load order. */
export function sortRows(rows: OrderRow[], mods: Map<string, ModSummary>, by: SortColumn, down: boolean): OrderRow[] {
  const text = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base", numeric: true });
  const compare: Record<SortColumn, (a: ModSummary, b: ModSummary) => number> = {
    name: (a, b) => text(a.name, b.name),
    author: (a, b) => text(a.authors[0] ?? "", b.authors[0] ?? ""),
    category: (a, b) => text(a.category ?? "", b.category ?? ""),
    changes: (a, b) => b.patch_count - a.patch_count,
    version: (a, b) => text(a.version, b.version),
  };
  const list = rows.flatMap((row, i) => {
    const mod = row.kind === "mod" ? mods.get(row.id) : undefined;
    return mod ? [{ row, mod, i }] : [];
  });
  return list.sort((a, b) => (down ? -1 : 1) * compare[by](a.mod, b.mod) || a.i - b.i).map((x) => x.row);
}

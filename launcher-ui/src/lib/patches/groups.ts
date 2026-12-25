// Root-cause groups and inferred edges (G10): patches that fail because code they anchor on did
// not apply fold under that code's patch, and the Order view names every anchor on another
// patch's code.
import type { DetectedConflict, FailureGroup, FailureMember } from "../bindings";
import { t } from "../i18n.svelte";

/** Conflicts that say a patch did not apply: these fold into a group. */
const FAILURE_KINDS = new Set(["broken_anchor_order", "broken_anchor_replaced", "patch_aborts_file"]);

/** "2 patches fail because Tactical HUD's Minimap is turned off." */
export function groupText(g: FailureGroup, modName: (id: string) => string): string {
  const n = g.members.length;
  const args = { count: n, mod: modName(g.root_mod), name: g.root_name };
  if (g.reason === "turned_off") return t("groups.fails_off", args);
  if (g.reason === "skipped") return t("groups.fails_skipped", args);
  return t("groups.fails_gone", args);
}

export type GroupMemberRow = { member: FailureMember; conflicts: DetectedConflict[] };

/** A conflicts list row: one conflict, or a group with its root's and members' conflicts folded in. */
export type ConflictRow =
  | { kind: "one"; conflict: DetectedConflict }
  | { kind: "group"; group: FailureGroup; root: DetectedConflict[]; members: GroupMemberRow[] };

/**
 * The conflicts list with each group's failures folded into one row, placed where its first
 * conflict was. A group with no conflict in the list adds no row.
 */
export function foldConflicts(conflicts: DetectedConflict[], groups: FailureGroup[]): ConflictRow[] {
  const key = (file: string, patch: string) => `${file}\n${patch}`;
  const owner = new Map<string, FailureGroup>();
  for (const g of groups) {
    owner.set(key(g.target_file, g.root), g);
    for (const m of g.members) owner.set(key(g.target_file, m.patch_id), g);
  }
  const rows: ConflictRow[] = [];
  const placed = new Map<FailureGroup, Extract<ConflictRow, { kind: "group" }>>();
  for (const c of conflicts) {
    const g = FAILURE_KINDS.has(c.kind) ? owner.get(key(c.target_file, c.patch_a_id)) : undefined;
    if (!g) {
      rows.push({ kind: "one", conflict: c });
      continue;
    }
    let row = placed.get(g);
    if (!row) {
      row = { kind: "group", group: g, root: [], members: g.members.map((member) => ({ member, conflicts: [] })) };
      placed.set(g, row);
      rows.push(row);
    }
    if (c.patch_a_id === g.root) row.root.push(c);
    else row.members.find((m) => m.member.patch_id === c.patch_a_id)?.conflicts.push(c);
  }
  return rows;
}

/** "Inferred: Compass uses Minimap's line" */
export function edgeText(user: string, source: string): string {
  return t("groups.inferred", { user, source });
}

// Texts of the batch-step undo dialog (D71, §9.5).
import type { JournalUndoChoice, JournalUndoPreview, PreviewImpact } from "../bindings";
import { qm, t } from "../i18n.svelte";
import { factionChanges, outcomeChanges } from "./impact";

/** `Undo "<label>"?`, with the label's own quotes dropped. */
export function journalTitle(label: string): string {
  return t("mods.undo_fix_dialog.title", { name: qm(label).replaceAll('"', "") });
}

/** What the undo does, in one sentence. */
export function journalBody(op: string): string {
  if (op === "compat_export") return t("journal.body_export");
  if (op === "migrated") return t("journal.body_migrated");
  return t("journal.undone");
}

/** The toast once the undo is done. */
export function journalDone(op: string): string {
  if (op === "compat_export") return t("journal.done_export");
  return t("journal.undone");
}

/** The two ways on when newer fixes clash, in the order the dialog lists them. */
export function journalChoices(): { value: JournalUndoChoice; label: string }[] {
  return [
    { value: "pause_newer", label: t("journal.pause_newer") },
    { value: "restore_paused", label: t("journal.restore_paused") },
  ];
}

/** The preview of `choice`, or of the plain undo when nothing clashes. */
export function choiceImpact(p: JournalUndoPreview, choice: JournalUndoChoice | null): PreviewImpact | null {
  if (p.clashes.length === 0) return p.impact_keep;
  if (choice === "pause_newer") return p.impact_pause;
  if (choice === "restore_paused") return p.impact_keep;
  return null;
}

/**
 * A summary of an impact, for the option's accessible description: everything the notes under
 * the option show (ImpactNotes), the faction warning (D73) included, since the notes are hidden
 * from screen readers.
 */
export function impactSummary(
  impact: PreviewImpact | null,
  modName: (modId: string) => string = (id) => id,
  name: (patchId: string) => string = (id) => id,
): string {
  if (!impact) return t("journal.not_ready");
  const parts: string[] = [];
  if (impact.breaks_file) parts.push(t("journal.would_break", { files: impact.compile_errors_new.join(", ") }));
  const factions = factionChanges(impact, modName);
  if (factions.length > 0) parts.push(t("journal.factions", { changes: factions.join("; ") }));
  const outcomes = outcomeChanges(impact, name);
  const stacks = (impact.stack_changes ?? []).length;
  const fixed = impact.compile_errors_fixed;
  const n = impact.files_changed.length;
  if (!impact.breaks_file && factions.length === 0 && outcomes.length === 0 && stacks === 0 && fixed.length === 0 && n === 0) {
    return t("journal.no_change");
  }
  if (outcomes.length > 0) parts.push(t("mods.fix_option.also", { effects: outcomes.join("; ") }));
  if (fixed.length > 0) parts.push(t("mods.fix_option.compiles_again", { files: fixed.join(", ") }));
  if (n > 0) parts.push(t("mods.impact_notes.changes_files", { count: n, files: impact.files_changed.join(", ") }));
  if (stacks > 0) parts.push(t("journal.order_at", { count: stacks }));
  return parts.join(" ");
}

/** Undo can run: the preview is back, and a choice is made when newer fixes clash. */
export function canUndo(p: JournalUndoPreview | null, failed: boolean, choice: JournalUndoChoice | null): boolean {
  if (failed) return true;
  if (!p) return false;
  return p.clashes.length === 0 || choice !== null;
}

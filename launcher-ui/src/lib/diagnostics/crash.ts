import type { CrashFinding, CrashFrame, CrashReport, CrashValue } from "../bindings";
import { i18n, t } from "../i18n.svelte";

/** A value as the crash handler read it: strings quoted, a table's naming fields, else its type. */
export function valueText(v: CrashValue): string {
  switch (v.value_type) {
    case "string":
      return `"${v.value}"`;
    case "nil":
      return "nil";
    case "number":
    case "boolean":
      return v.value;
    default:
      return v.value ? `${v.value_type} (${v.value})` : v.value_type;
  }
}

/** Whose a frame is, in a word or a mod name. */
export function frameOwner(f: CrashFrame, modName: (id: string) => string): string {
  switch (f.owner) {
    case "quartermaster":
      return "QuarterMaster";
    case "c":
      return t("crashlist.owner_builtin");
    case "game":
      return t("crashlist.owner_game");
    default:
      return f.mod_id ? modName(f.mod_id) : t("crashlist.mod_not_loaded");
  }
}

/** A finding's confidence, as shown. */
export function confidenceText(f: CrashFinding): string {
  return f.confidence === "high" ? t("crashlist.high") : f.confidence === "medium" ? t("crashlist.medium") : f.confidence === "low" ? t("crashlist.low") : f.confidence;
}

/** A report's kind, as shown: the known kinds by name, any other as written. */
export function crashKindText(kind: string): string {
  if (kind === "lua_runtime") return t("crashlist.kind_lua");
  if (kind === "rust_panic") return t("crashlist.kind_panic");
  return kind.replaceAll("_", " ");
}

export const confidenceTone = (f: CrashFinding): "accent" | "info" | "neutral" =>
  f.confidence === "high" ? "accent" : f.confidence === "medium" ? "info" : "neutral";

/**
 * Offer to turn the suspect off only when the report is sure enough: an older report (no
 * findings) as before, else a high or medium finding naming that mod.
 */
export function canDisableSuspect(c: CrashReport): boolean {
  const suspect = c.suspected_mod_id;
  if (!suspect) return false;
  const findings = c.findings ?? [];
  if (findings.length === 0) return true;
  return findings.some((f) => f.mod_id === suspect && f.confidence !== "low");
}

/**
 * When the report read the crash but nothing names a mod: the place it failed may only be where
 * bad content showed up. Null when a finding names something, or the report has no evidence.
 */
export function unownedNote(c: CrashReport): string | null {
  if ((c.findings ?? []).length > 0 || !c.evidence || c.evidence === "none") return null;
  const where = c.crashing_file ? `${c.crashing_file}${c.crashing_line !== null ? `:${c.crashing_line}` : ""}` : null;
  return where
    ? t("crashlist.unowned_where", { where })
    : t("crashlist.unowned");
}

export function runtimeContentNote(): string {
  return t("crashlist.runtime_content");
}

/** A crash hint in the player's language: the report carries a stable id beside its English text. */
export function crashHint(id: string | null | undefined, english: string): string {
  const key = `crash.hint.${id}`;
  return id && i18n.has(key) ? t(key) : english;
}

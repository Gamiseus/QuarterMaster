import type { CrashFinding, CrashFrame, CrashReport, CrashValue } from "../bindings";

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
      return "built-in";
    case "game":
      return "game";
    default:
      return f.mod_id ? modName(f.mod_id) : "a mod not loaded now";
  }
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
    ? `Nothing ties this crash to a mod. It failed in ${where}, which may be where bad content showed up rather than where it came from.`
    : "Nothing ties this crash to a mod.";
}

export const RUNTIME_CONTENT_NOTE =
  "These mods also gave the game content while it ran. None of it shows as a patch on the line that failed:";

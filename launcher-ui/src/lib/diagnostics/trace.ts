import type { DiagnosticRunPreview, DiagnosticRunResult, GlobalChange, HookCaller, HookCalls } from "../bindings";
import { t } from "../i18n.svelte";

/** Names typed into a field, split at commas and spaces, each once. */
export function parseNames(text: string): string[] {
  const out: string[] = [];
  for (const n of text.split(/[\s,]+/)) {
    if (n && !out.includes(n)) out.push(n);
  }
  return out;
}

/** The fields' starting text: the names the code checks flagged. */
export function suggestedText(p: DiagnosticRunPreview): { globals: string; hooks: string } {
  return { globals: p.globals.map((g) => g.name).join(", "), hooks: p.hooks.map((h) => h.name).join(", ") };
}

/** A chunk name as a file: `@main.lua` is main.lua, a module chunk is its file. */
export function sourceFile(source: string): string {
  const module = source.match(/^=?\[qm (\S+) "([^"]+)"\]$/);
  if (module) return `${module[2]} (module ${module[1]})`;
  return source.replace(/^[@=]/, "");
}

/** Who wrote a line: a mod's patch, or the game. */
function writer(modId: string | null | undefined, patchId: string | null | undefined, modName: (id: string) => string): string {
  if (!modId && !patchId) return t("trace.game_code");
  if (!modId) return t("trace.the_patch", { id: patchId });
  return patchId ? t("trace.mod_patch", { mod: modName(modId), id: patchId }) : modName(modId);
}

/** One change of a watched global, as a sentence. */
export function changeLine(c: GlobalChange, modName: (id: string) => string): string {
  const args = { who: writer(c.mod_id, c.patch_id, modName), file: sourceFile(c.source ?? ""), line: c.line ?? 0 };
  return c.value_type === "nil" ? t("trace.removed_by", args) : t("trace.set_by", { ...args, type: c.value_type });
}

export interface GlobalTrace {
  name: string;
  changes: GlobalChange[];
  /** How many different mods changed it; 2 or more is the usual sign of a clash. */
  mods: number;
}

/** The trace by watched global, in the order the names were given. */
export function globalTraces(r: DiagnosticRunResult): GlobalTrace[] {
  return (r.watched.globals ?? []).map((name) => {
    const changes = r.globals_trace.filter((c) => c.name === name).sort((a, b) => (a.seq ?? 0) - (b.seq ?? 0));
    const mods = new Set(changes.map((c) => c.mod_id).filter((m) => m)).size;
    return { name, changes, mods };
  });
}

/** "Never changed while the game loaded." or "Changed 3 times, by 2 mods." */
export function traceSummary(g: GlobalTrace): string {
  const n = g.changes.length;
  if (n === 0) return t("trace.never_set");
  const times = t("trace.set_times", { count: n });
  if (g.mods === 0) return t("trace.by_game", { times });
  return t("trace.by_mods", { times, count: g.mods });
}

/** One place that calls a watched function. */
export function callerLine(c: HookCaller, modName: (id: string) => string): string {
  return t("trace.caller", { file: sourceFile(c.source), line: c.line, count: c.calls ?? 0, who: writer(c.mod_id, c.patch_id, modName) });
}

/** "Called 3 times from 2 places." */
export function hookSummary(h: HookCalls): string {
  if (h.missing) return t("trace.missing");
  const total = h.total ?? 0;
  if (total === 0) return t("trace.never_called");
  const places = (h.callers ?? []).length;
  return t("trace.called", { times: t("trace.call_times", { count: total }), places: t("trace.places", { count: places }) });
}

/** What the result view says before the lists. */
export function resultStatus(r: DiagnosticRunResult): string {
  if (r.running) return t("trace.running");
  if (!r.reported) return t("trace.no_report");
  return t("trace.closed");
}

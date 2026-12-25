import type {
  DetectedConflict, FileStat, InsertPosition, PatchDetail, PatchExecutionRecord, PatchRegion, SharedStack, SimulationOverview,
} from "../bindings";
import { qm, t } from "../i18n.svelte";

export type ExplainContext = {
  a?: PatchDetail;
  b?: PatchDetail;
  /** The conflict file's records (for line numbers and which patch runs later). */
  records: PatchExecutionRecord[];
  modName: (id: string) => string;
  /** A patch's name by id, for when its details (`a`, `b`) are not loaded. */
  patchName?: (id: string) => string;
};

/** Pattern and regex patches have an anchor and a position; copy and module patches do not. */
export function anchorOf(d?: PatchDetail): { pattern: string; position: InsertPosition } | null {
  if (!d) return null;
  const def = d.definition;
  if ("pattern" in def) return { pattern: def.pattern.pattern, position: def.pattern.position };
  if ("regex" in def) return { pattern: def.regex.pattern, position: def.regex.position };
  return null;
}

/** What a patch does, in a few words: "replaces 1 line", "adds 2 lines after". */
export function actionOf(d: PatchDetail | undefined, rec?: PatchExecutionRecord): string {
  const a = anchorOf(d);
  const def = d?.definition;
  const payload = def && "pattern" in def ? def.pattern.payload : def && "regex" in def ? def.regex.payload : "";
  const n = payload ? payload.split("\n").length : (rec?.regions[0] ? rec.regions[0].end_line - rec.regions[0].start_line + 1 : 0);
  if (!a) return def && "module" in def ? t("explain.adds_module") : t("explain.copies_code");
  if (a.position === "at") return t("explain.replaces_with", { count: n });
  return a.position === "after" ? t("explain.adds_after", { count: n }) : t("explain.adds_before", { count: n });
}

/**
 * The inspector's "Runs as" value (§6.6): "3 insertions", or "one replacement (the lines are ambiguous)". Null when it
 * says nothing: a patch that keeps none of its lines runs as one replacement either way.
 */
export function runsAsValue(d: PatchDetail | undefined): string | null {
  const v = d?.runs_as;
  if (!v) return null;
  if (v.asks !== "edits" && (v.edits?.kept ?? 0) === 0) return null;
  // The service writes "Runs as " and a piece that is a message of its own.
  return qm(v.text.replace(/^Runs as /, ""));
}

/** One mod's version of a line two patches change (D49): its new text, or what it does instead. */
export function versionText(text: string | null | undefined): { text: string; code: boolean } {
  if (text == null) return { text: t("explain.one_block"), code: false };
  if (text === "") return { text: t("explain.removes_line"), code: false };
  return { text, code: true };
}

/** An info note (`multi_match`): shown with its patch, never counted as a conflict. */
export const isNote = (c: DetectedConflict): boolean => c.severity === "info";

/** The conflicts that wait to be settled: no notes, and none the player set aside. */
export function openConflicts(sim: Pick<SimulationOverview, "conflicts" | "dismissed_conflicts">): DetectedConflict[] {
  const gone = new Set(sim.dismissed_conflicts ?? []);
  return sim.conflicts.filter((c) => !isNote(c) && !gone.has(c.id));
}

/** Kinds with no patch record in a file: a module, a `[vars]` name, an image rule or a weapon tag. */
const RECORDLESS = new Set(["duplicate_module", "shadowed_file", "var_collision", "same_key", "replaced_module_compile_error"]);

/** A mod module that does not compile (plan 2e Phase D 6.2), not a patched file. */
export const isModuleCompileError = (c: DetectedConflict): boolean => c.kind === "compile_error" && c.id.startsWith("compile-module:");

/** A conflict no file view lists: no patch record ties it to a line. */
export const isRecordless = (c: DetectedConflict): boolean => RECORDLESS.has(c.kind) || isModuleCompileError(c);

/** The conflicts (not notes) that no file in `stats` lists, so the Patches tab lists them apart. */
export function unlistedConflicts(conflicts: DetectedConflict[], stats: FileStat[]): DetectedConflict[] {
  const files = new Set(stats.map((s) => s.target_file));
  return conflicts.filter((c) => !isNote(c) && (isRecordless(c) || !files.has(c.target_file)));
}

/** `s` with its first letter in upper case. */
const upperFirst = (s: string) => (s ? s[0].toUpperCase() + s.slice(1) : s);

/** Record warning codes with a plain text after `<code>:<key>: `. */
const NOTE_CODES = ["needs_patch", "edits_refused", "hunk_skipped"];

/**
 * A record's warnings that say why a patch ran as it did, in plain words: a patch it needs (D64), one that ran as one
 * replacement (D47), or an edit it skipped (D49). Other warnings are left out.
 */
export function recordNotes(r: PatchExecutionRecord | null | undefined): string[] {
  return (r?.warnings ?? []).flatMap((w) => {
    const code = NOTE_CODES.find((c) => w.startsWith(`${c}:`));
    if (!code) return [];
    // "<code>:<key>: <text>"
    const rest = w.slice(code.length + 1);
    const at = rest.indexOf(": ");
    const text = qm((at === -1 ? rest : rest.slice(at + 2)).trim());
    return text ? [`${upperFirst(text.replace(/\.$/, ""))}.`] : [];
  });
}

/**
 * The simulation's order reports as notes (G15): order rules a stronger one replaced, names no patch matches, and
 * places a patch does not use, each with the patch and why.
 */
export function orderNotes(o: SimulationOverview, patchName: (id: string) => string = (id) => id): string[] {
  return [
    ...(o.overridden_rules ?? []).map((r) => t("explain.rule_not_used", { rule: qm(r).replace(/\.$/, "") })),
    ...(o.unknown_ids ?? []).map((id) => t("explain.rule_unknown", { id })),
    // The reason names the patch already.
    ...(o.suspended_rungs ?? []).map((r) => `${upperFirst(qm(r.reason)).replace(/\.$/, "")}.`),
    ...(o.invalid_rungs ?? []).map((r) => t("explain.rung_unused", { patch: patchName(r.patch_id), n: r.rung + 1, detail: qm(r.detail).replace(/\.$/, "") })),
  ];
}

/** A module replaces the record's file, so the game never runs the patch (G1). */
export const isShadowed = (r: PatchExecutionRecord): boolean => r.warnings.some((w) => w.startsWith("shadowed_by_module:"));

const nameOf = (d: PatchDetail | undefined, fallback: string) => qm(d?.name) ?? d?.patch_id ?? fallback;
const named = (ctx: ExplainContext, id: string) => (id ? (ctx.patchName?.(id) ?? id) : id);

/** A finding of the semantic checks (D69): a warning or a note, never a launch blocker. */
export const isSemantic = (c: DetectedConflict): boolean => c.id.startsWith("semantic:");

/** What a semantic finding is about: the global or function after the id's last "@" (what mod.json `overrides` names). */
export function semanticName(c: DetectedConflict): string {
  const at = c.id.lastIndexOf("@");
  return isSemantic(c) && at !== -1 ? c.id.slice(at + 1) : "";
}

/** A key_collision name ("ctrl+shift+f9") as the player sees it ("Ctrl+Shift+F9"). */
export function keyLabel(name: string): string {
  const m = /^((?:(?:alt|ctrl|gui|shift)\+)*)(.+)$/.exec(name);
  if (!m) return name;
  const mods = m[1].split("+").filter((x) => x !== "").map((x) => x[0].toUpperCase() + x.slice(1));
  const key = m[2].length === 1 || /^f\d+$/.test(m[2]) ? m[2].toUpperCase() : m[2];
  return [...mods, key].join("+");
}

function regionOf(records: PatchExecutionRecord[], id: string | null): PatchRegion | undefined {
  return records.find((r) => r.patch_id === id)?.regions[0];
}

/** One plain sentence or two saying what went wrong (spec 10.1, "What happened"). */
export function explainConflict(c: DetectedConflict, ctx: ExplainContext): string {
  const modA = ctx.modName(c.mod_a_id);
  const modB = c.mod_b_id ? ctx.modName(c.mod_b_id) : "";
  const patchA = nameOf(ctx.a, named(ctx, c.patch_a_id));
  const file = c.target_file;

  switch (c.kind) {
    case "broken_anchor_replaced":
    case "broken_anchor_order": {
      const anchorA = anchorOf(ctx.a);
      const took = c.consumer ? consumerSentence(c, ctx, anchorA?.position) : null;
      if (took) return took;
      const regionB = regionOf(ctx.records, c.patch_b_id);
      const posB = anchorOf(ctx.b)?.position;
      if (c.mod_b_id && regionB && posB) {
        const lineB = posB === "at" ? regionB.start_line : posB === "after" ? regionB.start_line - 1 : regionB.end_line + 1;
        const first =
          posB === "at" ? t("explain.b_replaces", { mod: modB, line: lineB, file }) :
          posB === "after" ? t("explain.b_adds_after", { mod: modB, line: lineB, file }) : t("explain.b_adds_before", { mod: modB, line: lineB, file });
        return `${first} ${lostSentence(modA, patchA, anchorA?.position ?? "at")}`;
      }
      if (c.mod_b_id) {
        return t("explain.changed_first", { modA, patchA, file, modB });
      }
      return anchorA
        ? t("explain.not_found_pattern", { modA, patchA, file, pattern: anchorA.pattern.trim() })
        : t("explain.not_found", { modA, patchA, file });
    }
    case "overlapping_region": {
      const ra = regionOf(ctx.records, c.patch_a_id);
      const rb = regionOf(ctx.records, c.patch_b_id);
      const start = ra && rb ? Math.max(ra.start_line, rb.start_line) : 0;
      const end = ra && rb ? Math.min(ra.end_line, rb.end_line) : -1;
      if (ra && rb && start <= end) {
        const lines = start === end ? t("explain.line", { line: start }) : t("explain.lines", { from: start, to: end });
        const ia = ctx.records.findIndex((r) => r.patch_id === c.patch_a_id);
        const ib = ctx.records.findIndex((r) => r.patch_id === c.patch_b_id);
        const later = ib > ia ? modB : modA;
        return t("explain.both_change", { modA, modB, lines, file, later });
      }
      if (rb) {
        // The later patch replaced what the earlier one wrote, so only its lines remain.
        const patchB = nameOf(ctx.b, named(ctx, c.patch_b_id ?? ""));
        const at = rb.start_line === rb.end_line ? t("explain.line", { line: rb.start_line }) : t("explain.lines", { from: rb.start_line, to: rb.end_line });
        return t("explain.replaces_added", { modB, patchB, modA, patchA, file, at });
      }
      return t("explain.same_lines", { modA, modB, file });
    }
    case "sites_lost": {
      const [lost, total] = c.sites_lost ?? [0, 0];
      const took = c.consumer ? consumerSentence(c, ctx, anchorOf(ctx.a)?.position) : null;
      const count = total > 0 ? t("explain.n_of_places", { lost, total }) : t("explain.some_places");
      const what = modB ? t("explain.lost_to", { modA, patchA, count, file, modB }) : t("explain.lost", { modA, patchA, count, file });
      return `${took ? took + " " : ""}${what}`;
    }
    case "duplicate_module":
      return t("explain.duplicate_module", { modA, modB, file });
    case "shadowed_file":
      return t("explain.shadowed_file", { modA, file });
    case "target_matches_several":
      return t("explain.target_matches_several", { modA, patchA, file });
    case "target_without_boundary":
      return t("explain.target_without_boundary", { modA, patchA, file });
    case "patch_aborts_file":
      return t("explain.patch_aborts_file", { modA, patchA, file });
    case "sites_gained":
      return t("explain.sites_gained", { modB, modA, patchA, file });
    case "multi_match":
      return t("explain.multi_match", { modA, patchA, file });
    case "target_is_module":
      return t("explain.target_is_module", { modA, patchA, file, modB });
    case "var_collision":
      return t("explain.var_collision", { modA, modB });
    case "same_key": {
      const name = c.patch_a_id.slice(c.patch_a_id.indexOf(":") + 1);
      if (c.patch_a_id.startsWith("weapon:")) return t("explain.same_weapon", { modA, modB, name });
      return t("explain.same_sprite", { modA, modB, name });
    }
    case "capture_before_define": {
      const name = semanticName(c) || t("explain.a_function");
      return t("explain.capture", { modA, patchA, name, modB });
    }
    case "redefined_global": {
      const name = semanticName(c) || t("explain.same_function");
      if (c.description.includes("depends on when")) {
        return t("explain.redefined_when", { modA, modB, name });
      }
      return t("explain.redefined", { modA, modB, name });
    }
    case "dead_code":
      if (isNote(c)) return t("explain.dead_note", { modA, patchA, file });
      return modB ? t("explain.dead_from", { modA, patchA, file, modB }) : t("explain.dead", { modA, patchA, file });
    case "early_return_shadow": {
      const patchB = nameOf(ctx.b, named(ctx, c.patch_b_id ?? ""));
      const where = semanticName(c) || file;
      return t("explain.early_return", { modB, patchB, where, modA, patchA, file });
    }
    case "table_literal_reset": {
      const name = semanticName(c) || t("explain.a_table");
      return t("explain.table_reset", { modB, name, modA });
    }
    case "shared_file_writer": {
      const name = semanticName(c) || t("explain.same_file");
      if (isNote(c)) return t("explain.save_note", { modA, modB, name });
      if (c.description.includes("Neither reads")) {
        return t("explain.save_neither", { modA, modB, name });
      }
      return t("explain.save_one", { modA, modB, name });
    }
    case "key_collision": {
      const key = keyLabel(semanticName(c)) || t("explain.same_key_word");
      return c.description.includes("player releases") ? t("explain.key_released", { modA, modB, key }) : t("explain.key_pressed", { modA, modB, key });
    }
    case "double_hook": {
      const name = semanticName(c) || t("explain.same_function");
      return t("explain.double_hook", { modA, modB, name });
    }
    case "bypassed_hook": {
      const name = semanticName(c) || t("explain.it");
      if (c.description.includes(" tests `")) {
        return t("explain.bypassed_test", { modB, name, modA, patchA });
      }
      return t("explain.bypassed_call", { modB, name, modA, patchA });
    }
    case "shared_field": {
      const name = semanticName(c) || t("explain.one");
      return t("explain.shared_field", { modA, modB, name });
    }
    case "name_collision": {
      const name = semanticName(c);
      if (name.startsWith("menuPage=")) {
        return t("explain.menu_page", { modA, modB, page: name.slice("menuPage=".length) });
      }
      return t("explain.button_name", { modA, modB, name: name || t("explain.same_function") });
    }
    case "block_balance": {
      if (c.patch_b_id) {
        const patchB = nameOf(ctx.b, named(ctx, c.patch_b_id));
        // The service says why the partner falls short: turned off, fewer places, or not applied.
        const why = c.description.includes("applied at fewer places")
          ? t("explain.why_fewer")
          : c.description.includes("is turned off")
            ? t("explain.why_off")
            : t("explain.why_not_applied");
        return t("explain.blocks_pair", { modA, patchA, patchB, file, why });
      }
      return t("explain.blocks", { modA, patchA, file });
    }
    case "moved_scope": {
      const name = semanticName(c) || t("explain.another_function");
      return t("explain.moved_scope", { modA, patchA, name });
    }
    case "free_name_changed": {
      const name = semanticName(c) || t("explain.a_name");
      return t("explain.free_name", { name, modA, patchA });
    }
    case "same_line_edit": {
      const at = c.same_line ? t("explain.line", { line: c.same_line.line }) : t("explain.the_same_line");
      return t("explain.same_line", { modA, modB, at, file });
    }
    default:
      return qm(c.description);
  }
}

const quote = (text: string) => `"${text.trim()}"`;

/** "<A> adds code after that line, so "<patch>" can no longer find it." by where A's code goes. */
function lostSentence(modA: string, patchA: string, posA: InsertPosition | undefined): string {
  if (posA === "after") return t("explain.lost_after", { modA, patchA });
  if (posA === "before") return t("explain.lost_before", { modA, patchA });
  if (posA === "at") return t("explain.lost_at", { modA, patchA });
  return t("explain.lost_looks", { modA, patchA });
}

/** What the patch that took A's line did to it (§9.1), as one or two sentences; null when unknown. */
function consumerSentence(c: DetectedConflict, ctx: ExplainContext, posA: InsertPosition | undefined): string | null {
  const k = c.consumer;
  if (!k) return null;
  const modA = ctx.modName(c.mod_a_id);
  const modB = ctx.modName(k.mod_id);
  const patchA = nameOf(ctx.a, named(ctx, c.patch_a_id));
  const file = c.target_file;
  const line = k.site_line > 0 ? t("explain.line", { line: k.site_line }) : t("explain.a_line");
  const lost = lostSentence(modA, patchA, posA);
  const added = (k.new_text ?? "").split("\n").filter((l) => l.trim() !== "").length;
  switch (k.kind) {
    case "rewritten_1to1":
      return t("explain.k_rewritten", { modB, line, file, lost });
    case "replaced_by_block":
      return t("explain.k_block", { modB, line, file, count: added, lost });
    case "deleted":
      return t("explain.k_deleted", { modB, line, file, lost });
    case "reemitted":
      return t("explain.k_reemitted", { modB, line, file, old: quote(k.old_text), patchA });
    case "split":
      return t("explain.k_split", { modB, patchA, line, file, modA });
  }
}

/** The line a card shows for a fix that puts code next to another mod's code. */
export function fallbackLine(modB: string): string {
  return t("explain.fallback", { mod: modB });
}

/**
 * Why a patch's code sits where it does at a shared line, for each line where stacking moved it:
 * "Tactical Overhaul loads after GCore, so its code goes below GCore's at line 16."
 */
export function stackSentences(patchId: string, stacks: SharedStack[], modName: (id: string) => string): string[] {
  return stacks.flatMap((s) => {
    const b = s.blocks.find((x) => x.patch_id === patchId);
    const r = b?.reason;
    if (!b || !r) return [];
    const me = modName(b.mod_id);
    const line = s.file_line;
    switch (r.kind) {
      case "below_dependency":
        return [t("explain.stack_below_dependency", { me, of: modName(r.of), line })];
      case "above_dependent":
        return [t("explain.stack_above_dependent", { me, of: modName(r.of), line })];
      case "load_order":
        return [t("explain.stack_load_order", { me, line })];
      case "unsatisfiable":
        return [t("explain.stack_unsatisfiable", { me, line, below: modName(r.below), above: modName(r.above) })];
      case "guard_clamped":
        return [t("explain.stack_guard_clamped", { me, line })];
      case "user_rule":
        return [t("explain.stack_user_rule", { me, line })];
      case "compat_rule":
        return [t("explain.stack_compat_rule", { me, mod: modName(r.mod_id), line })];
      case "author_hint": {
        if (r.of === b.mod_id) {
          return [r.hint === "first" ? t("explain.stack_hint_first_own", { me, line }) : t("explain.stack_hint_last_own", { me, line })];
        }
        return [r.hint === "first" ? t("explain.stack_hint_first", { of: modName(r.of), me, line }) : t("explain.stack_hint_last", { of: modName(r.of), me, line })];
      }
    }
  });
}

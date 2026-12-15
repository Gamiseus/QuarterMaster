import type { FixesView, FixView } from "../../src/lib/bindings";

/** A working Disable fix; `over` changes any field. */
export function fix(over: Partial<FixView> = {}): FixView {
  return {
    id: "fx_1", label: "Turn off Hotkeys", kind: "disable", status: { state: "active" }, status_text: "Working", target_file: "scripts/ui/keys.lua",
    patch: { patch_id: "menu-hotkeys", mod_id: "gmenu", name: "Hotkeys", mod_name: "GMenu" }, related: [], source: "patch_toggle",
    provenance: { created_at: "2026-11-07T10:30:00Z", source: "patch_toggle" }, paused: false, fallback_text: null, drift: null,
    can_export: true, export_blocked_reason: null, legacy: false, ...over,
  };
}

export function view(list: FixView[], over: Partial<FixesView> = {}): FixesView {
  return {
    profile_id: "p1", fixes: list, suggestions: [], suggestions_pending: false, suggestions_note: null, stacking: "dependencies", stacking_acknowledged: true, plan_error: null, load_errors: [], plan_note: null, unreadable_fixes: 0,
    journal: [], migrated: true, migration_error: null, ...over,
  };
}

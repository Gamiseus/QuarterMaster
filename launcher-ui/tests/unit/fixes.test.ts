import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ModProfile, ModUpdateInfo, SolverDiagnostic, UpdatesReport } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const resolution = { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" };

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    modSetEnabled: vi.fn((id: string, enabled: boolean) => ok({ id, enabled })),
    loadOrderGet: vi.fn(() => ok({ status: "ready", data: resolution })),
    loadOrderSet: vi.fn(() => ok(resolution)),
    catalogGet: vi.fn(() => new Promise(() => {})),
  },
}));

import { fixFor } from "../../src/lib/modlist/fixes";
import { app } from "../../src/lib/stores/app.svelte";
import { catalog } from "../../src/lib/stores/catalog.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { selection } from "../../src/lib/stores/selection.svelte";
import { modList } from "../../src/screens/mods/modlist-controller.svelte";
import { modsView } from "../../src/screens/mods/mods-view.svelte";
import { runFix } from "../../src/screens/mods/run-fix.svelte";

const installed = [
  mod("gcore", { name: "GCore", enabled: false }),
  mod("gmenu", { name: "GMenu", version: "1.2.1" }),
  mod("hud", { name: "Tactical HUD" }),
  mod("ai", { name: "AI Tweaks" }),
];

function diag(kind: string, mod_id: string, related_mod_id: string | null): SolverDiagnostic {
  return { severity: "error", kind, mod_id, related_mod_id, message: "" };
}

function report(list: Partial<ModUpdateInfo>[]): UpdatesReport {
  return {
    checked_at: "",
    rate_limit_mode: "normal",
    launcher: {} as UpdatesReport["launcher"],
    mods: list.map((m) => ({ update_available: true, latest_version: "2.0.0", download_url: "https://x/y.zip", ...m }) as ModUpdateInfo),
  };
}

describe("fixFor", () => {
  it("missing_virtual_dependency_offers_catalog", () => {
    // A `requires` key that no installed mod has (a virtual name, or a mod not installed yet).
    expect(fixFor(diag("missing_dependency", "gmenu", "ui-framework"), installed, null)).toEqual({
      label: "Find ui-framework in catalog",
      action: { kind: "browse", text: "ui-framework" },
    });
  });

  it("version mismatch: update the dependency when an update can be installed, else disable the mod", () => {
    const d = diag("version_mismatch", "hud", "gmenu");
    expect(fixFor(d, installed, report([{ mod_id: "gmenu" }]))).toEqual({
      label: "Update GMenu",
      action: { kind: "update", modId: "gmenu" },
    });
    expect(fixFor(d, installed, report([{ mod_id: "gmenu", download_url: null }]))).toEqual({
      label: "Disable Tactical HUD",
      action: { kind: "disable", ids: ["hud"] },
    });
    expect(fixFor(d, installed, null)?.label).toBe("Disable Tactical HUD");
  });

  it("conflict: disable the other mod", () => {
    expect(fixFor(diag("conflict", "hud", "ai"), installed, null)).toEqual({
      label: "Disable AI Tweaks",
      action: { kind: "disable", ids: ["ai"] },
    });
  });

  it("cycle: open the load order tab", () => {
    expect(fixFor(diag("cycle", "hud", "ai"), installed, null)).toEqual({
      label: "Open load order",
      action: { kind: "open", modId: "hud", tab: "load-order" },
    });
  });

  it("anything else has no fix", () => {
    expect(fixFor(diag("game_version", "hud", null), installed, null)).toBeNull();
    expect(fixFor(diag("recommendation", "hud", "x"), installed, null)).toBeNull();
    expect(fixFor(diag("missing_dependency", "hud", null), installed, null)).toBeNull();
  });
});

describe("runFix", () => {
  const profile: ModProfile = {
    id: "p1",
    name: "P1",
    created_at: "",
    updated_at: "",
    enabled_mods: ["gmenu", "hud", "ai"],
    mod_priorities: { gcore: 10, gmenu: 20, hud: 30, ai: 40 },
    separators: [],
    locked_mods: [],
  };

  beforeEach(() => {
    vi.clearAllMocks();
    modList.reset();
    selection.clear();
    catalog.reset();
    app.startupDone = true;
    app.page = "settings";
    app.mode = "engine";
    modsView.tab = "installed";
    modsView.detailTab = "overview";
    mods.list = { status: "ready", data: installed };
    profiles.active = structuredClone(profile);
  });

  it("browse_fix_opens_mods_browse_from_other_screen", async () => {
    await runFix({ kind: "browse", text: "ui-framework" });
    expect(app.mode).toBe("launcher");
    expect(app.page).toBe("mods");
    expect(modsView.tab).toBe("browse");
    expect(catalog.text).toBe("ui-framework");
    expect(catalog.query.text).toBe("ui-framework");
  });

  it("open_fix_selects_mod_and_load_order_tab", async () => {
    await runFix({ kind: "open", modId: "hud", tab: "load-order" });
    expect(app.page).toBe("mods");
    expect(modsView.tab).toBe("installed");
    expect(selection.focused).toBe("hud");
    expect([...selection.selected]).toEqual(["hud"]);
    expect(modsView.detailTab).toBe("load-order");
  });
});

import { describe, expect, it } from "vitest";
import { healthRows, loadWarningsRow, runtimeWarningsText } from "../../src/lib/diagnostics/health";
import { healthReport } from "./diag-fixtures";

const w = (mod_id: string | null, text: string) => ({ level: "warn", area: "Pools", mod_id, at: null, text });
const base = { launch_config_error: null, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] };

describe("runtime warnings of the last run", () => {
  it("counts them by mod and shows the first", () => {
    expect(runtimeWarningsText(base)).toBeNull();
    const p = { ...base, runtime_warnings: [w("a", "first one"), w("b", "x"), w("b", "y"), w(null, "z")], runtime_warnings_dropped: 2 };
    expect(runtimeWarningsText(p, (id) => id.toUpperCase())).toBe(
      "QuarterMaster logged 6 warnings while the game ran: 2 about B, 1 about A, 1 with no mod named, 2 more not kept. The first: [Pools] first one The game log has them all.",
    );
  });

  it("is a warn row on the health card", () => {
    const report = {
      ...base,
      qm_version: "2.4.0",
      timestamp: "t",
      profile_id: null,
      total_patches_applied: 0,
      total_warnings: 0,
      total_failures: 0,
      builtin_matches: 0,
      records: [],
      runtime_warnings: [w("a", "t")],
    };
    const rows = healthRows(
      healthReport({ patch_report: report }),
      false,
      null,
    );
    const row = rows.find((r) => r.label === "Last run: warnings");
    expect(row?.tone).toBe("warn");
    expect(row?.detail).toContain("1 warning while the game ran: 1 about a.");
  });

  it("a faction left out at load is a red row, before its problems", () => {
    expect(loadWarningsRow(base)).toBeNull();
    const row = loadWarningsRow({
      ...base,
      load_warnings: [
        "example_mod: faction.toml was not loaded because of errors; the game runs without this faction",
        'example_mod: faction.toml: weapons[0] (m1).side_sprite: file "x.png" not found in the mod folder.',
      ],
    });
    expect(row?.tone).toBe("danger");
    expect(row?.detail).toBe(
      'example_mod: faction.toml was not loaded because of errors; the game runs without this faction. 1 problem in the mods\' files when the game loaded them. The first: example_mod: faction.toml: weapons[0] (m1).side_sprite: file "x.png" not found in the mod folder.',
    );
    expect(loadWarningsRow({ ...base, load_warnings: ["other_mod: a note"] })?.tone).toBe("warn");
  });
});

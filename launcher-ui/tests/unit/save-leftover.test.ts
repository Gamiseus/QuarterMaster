import { beforeEach, describe, expect, it } from "vitest";
import type { SaveCleanup, SaveSlotSummary, SaveSummary } from "../../src/lib/bindings";
import { handlers, leftoverOf, modDataOf, resetLeftovers } from "../../src/lib/mock/handlers/saves";
import { state } from "../../src/lib/mock/state";
import { cleanedText, leftoverNote, leftoverRows } from "../../src/lib/saves/leftover";

const list = () => handlers.saves_list({}) as SaveSlotSummary[];
const slot = (id: string) => list().find((s) => s.profile.id === id)!;
const cleanup = (id: string, fields: string[]) => handlers.save_cleanup({ id, fields }) as SaveCleanup;

beforeEach(() => {
  state.init = { saveLeftover: true };
  resetLeftovers();
});

describe("mock save leftovers (mirrors qm-manager save_cleanup)", () => {
  it("lists what removed mods left, and which values one mod alone wrote", () => {
    const l = slot("ironman").leftover!;
    expect(l.mods).toEqual(["old_perks", "trench_kit"]);
    expect(l.fields).toEqual(["perkPoints", "sharedStash", "trenchKit"]);
    expect(l.cleanable).toEqual(["perkPoints", "trenchKit"]);
    expect(l.owners?.sharedStash).toEqual(["old_perks", "trench_kit"]);
    expect(slot("default").leftover).toBeNull();
  });

  it("removes only what was asked, after a backup, and never a shared value", () => {
    expect(() => cleanup("ironman", ["sharedStash"])).toThrow(/not cleaned up/);
    expect(() => cleanup("ironman", [])).toThrow(/not cleaned up/);
    expect(() => cleanup("default", ["perkPoints"])).toThrow(/not cleaned up/);
    expect(slot("ironman").profile.backups ?? []).toEqual([]);

    const done = cleanup("ironman", ["perkPoints"]);
    expect(done.removed).toEqual(["perkPoints"]);
    const s = slot("ironman");
    expect(s.profile.backups?.[0]).toMatchObject({ id: done.backup_id, label: "Before clean up" });
    expect(s.leftover!.cleanable).toEqual(["trenchKit"]);
    cleanup("ironman", ["trenchKit"]);
    // The shared value stays listed; nothing more can be removed.
    expect(leftoverOf("ironman")).toMatchObject({ fields: ["sharedStash"], cleanable: [] });
  });
});

describe("save leftover texts", () => {
  it("says how many values and whose", () => {
    const l = leftoverOf("ironman")!;
    expect(leftoverNote(l)).toBe("This save has 3 values from mods no profile on this slot loads: old_perks, trench_kit.");
    expect(leftoverNote({ mods: ["a"], fields: ["x"], cleanable: ["x"], owners: { x: ["a"] } })).toBe(
      "This save has 1 value from a mod no profile on this slot loads: a.",
    );
  });

  it("puts the removable values first", () => {
    expect(leftoverRows(leftoverOf("ironman")!)).toEqual([
      { field: "perkPoints", mods: ["old_perks"], cleanable: true },
      { field: "trenchKit", mods: ["trench_kit"], cleanable: true },
      { field: "sharedStash", mods: ["old_perks", "trench_kit"], cleanable: false },
    ]);
  });

  it("confirms with the count", () => {
    expect(cleanedText(1, "Ironman")).toBe("Removed 1 value from Ironman. A backup was made first.");
    expect(cleanedText(2, "Ironman")).toBe("Removed 2 values from Ironman. A backup was made first.");
  });
});

describe("mock QM.Save data (mirrors qm-manager remove_mod_data)", () => {
  const detail = (id: string) => handlers.save_detail({ id }) as SaveSummary;
  const removeData = (id: string, modId: string) => handlers.save_remove_mod_data({ id, modId }) as SaveCleanup;

  beforeEach(() => {
    state.init = { modSave: true };
  });

  it("lists each mod's data with its save field and keys", () => {
    expect(detail("default").mod_data).toEqual([
      { mod_id: "field_diary", field: "mod_save_field_diary", keys: ["entries"] },
      { mod_id: "gcore", field: "mod_save_gcore", keys: ["best_streak", "kills"] },
    ]);
    expect(detail("ironman").mod_data).toBeUndefined();
  });

  it("removes one mod's data after a backup, and refuses a mod with none", () => {
    expect(() => removeData("default", "old_perks")).toThrow(/not removed/);
    expect(() => removeData("ironman", "gcore")).toThrow(/not removed/);
    const done = removeData("default", "field_diary");
    expect(done.removed).toEqual(["mod_save_field_diary"]);
    expect(slot("default").profile.backups?.[0]).toMatchObject({ id: done.backup_id, label: "Before clean up" });
    expect(modDataOf("default")?.map((d) => d.mod_id)).toEqual(["gcore"]);
    removeData("default", "gcore");
    expect(detail("default").mod_data).toBeUndefined();
  });
});

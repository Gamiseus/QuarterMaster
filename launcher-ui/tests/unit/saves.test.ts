import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SaveSlotSummary } from "../../src/lib/bindings";
import { soldier, summary } from "./save-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    savesList: vi.fn(),
    saveDetail: vi.fn(),
    savesCompare: vi.fn(),
    saveActivate: vi.fn(() => ok(null)),
    saveClone: vi.fn(),
    saveBackup: vi.fn(),
    saveRestore: vi.fn(() => ok(null)),
    saveDeleteBackup: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { dossierText, isEmptySave, modeSections, soldierRows } from "../../src/lib/saves/dossier";
import { slotTags } from "../../src/lib/saves/tags";
import { diffFingerprints } from "../../src/lib/saves/fingerprint";
import { formatBytes, formatTimestamp } from "../../src/lib/saves/format";
import { saves } from "../../src/lib/stores/saves.svelte";

const slots: SaveSlotSummary[] = [
  { profile: { id: "default", name: "Main Campaign", created_at: "", last_played_at: null }, is_active: true, tamper_note: null },
  { profile: { id: "ironman", name: "Ironman", created_at: "", last_played_at: null }, is_active: false, tamper_note: null },
];

beforeEach(() => {
  vi.clearAllMocks();
  saves.reset();
  saves.list = slots.map((s) => structuredClone(s));
});

describe("save logic", () => {
  it("mode_sections_skip_modes_without_progress", () => {
    const campaign = summary({ day: 14, campaign_rank_title: "Captain", campaign_experience: 820, campaign_kills: 311 });
    expect(modeSections(campaign).map((m) => m.mode)).toEqual(["campaign"]);
    const rows = modeSections(campaign)[0].rows;
    expect(rows.find((r) => r.label === "Rank")?.value).toBe("Captain");
    expect(rows.find((r) => r.label === "Kills")?.value).toBe("311");

    const both = summary({ day: 2, classic_max_wave: 31, classic_total_kills: 1520, rank_title: "Squad Commander" });
    expect(modeSections(both).map((m) => m.mode)).toEqual(["campaign", "classic"]);
    expect(modeSections(both)[1].rows).toContainEqual({ label: "Total kills", value: "1,520" });

    const trench = summary({ trench_xp: 50, trench_sectors: ["A", "B"] });
    expect(modeSections(trench).map((m) => m.mode)).toEqual(["trench"]);
  });

  it("empty_slot_has_no_sections", () => {
    const empty = summary({ file_name: "saveMNB3.lua (New / Empty Slot)", area_of_operations: "No Campaign Started" });
    expect(isEmptySave(empty)).toBe(true);
    expect(modeSections(empty)).toEqual([]);
    expect(soldierRows(empty)).toEqual([]);
  });

  it("dossier_text_lists_every_mode", () => {
    const s = summary({
      day: 14, campaign_experience: 820, classic_max_wave: 31, trench_xp: 50, ribbons: [1, 4],
      deployed_squad: [{ ...soldier("Doc"), award_icons: [3] }], reserve_soldiers: [soldier("Kid")],
    });
    const text = dossierText(s, { name: "Main Campaign", active_mods_fingerprint: { gcore: "1.4.0" } });
    expect(text.startsWith("Main Campaign: dossier\n")).toBe(true);
    for (const heading of ["CAMPAIGN", "CLASSIC", "TRENCH", "SQUAD", "SOLDIERS", "RIBBONS", "MODS LAST USED"]) {
      expect(text).toContain(`\n${heading}\n`);
    }
    expect(text).toContain("Doc (Corporal, Rifleman): level 3, 4 kills, 1 awards");
    expect(text).toContain("  gcore 1.4.0");
  });

  it("slot_tags_follow_the_contract", () => {
    const base = { id: "x", name: "X", created_at: "", last_played_at: null };
    expect(slotTags(base).map((t) => t.label)).toEqual(["Vanilla"]);
    expect(slotTags({ ...base, tags: { modded: true, edited: true }, locked_vanilla: true }).map((t) => t.label)).toEqual([
      "Modded",
      "Edited",
      "Locked",
    ]);
    expect(slotTags({ ...base, builtin: true, locked_vanilla: true }).map((t) => t.label)).toEqual(["Built in", "Vanilla", "Locked"]);
  });

  it("diff_fingerprints_added_removed_changed", () => {
    expect(
      diffFingerprints({ gcore: "1.4.0", gmenu: "1.2.1", old: "1.0.0" }, { gcore: "1.4.0", gmenu: "1.3.0", fresh: "0.1.0" }),
    ).toEqual({ added: ["fresh"], removed: ["old"], changed: [{ id: "gmenu", from: "1.2.1", to: "1.3.0" }] });
  });

  it("formats backup sizes and zoned timestamps", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(3 * 1024 * 1024)).toBe("3.0 MB");
    const shown = formatTimestamp("2026-11-06T10:15:30.123-05:00[America/New_York]");
    expect(shown).toMatch(/2026/);
    expect(shown).not.toContain("[");
    expect(formatTimestamp("garbage")).toBe("garbage");
  });
});

describe("saves store", () => {
  it("detail_drops_stale_response", async () => {
    let first!: (v: unknown) => void;
    vi.mocked(commands.saveDetail)
      .mockImplementationOnce(() => new Promise((r) => (first = r)) as never)
      .mockImplementationOnce(() => ok(summary({ day: 9 })));
    const slow = saves.loadDetail("default");
    await saves.loadDetail("default");
    first({ status: "ok", data: summary({ day: 1 }) });
    await slow;
    expect(saves.detail.get("default")).toMatchObject({ status: "ready", data: { day: 9 } });
  });

  it("clears details on a saves invalidation", async () => {
    vi.mocked(commands.saveDetail).mockImplementation(() => ok(summary()));
    vi.mocked(commands.savesList).mockImplementation(() => ok(slots));
    await saves.loadDetail("default");
    saves.handle({ type: "invalidated", scope: "saves" });
    await vi.waitFor(() => expect(saves.detail.size).toBe(0));
  });

  it("keeps a deleted slot's dossier until the list is without the slot", async () => {
    vi.mocked(commands.saveDetail).mockImplementation(() => ok(summary()));
    const answers: ((v: unknown) => void)[] = [];
    vi.mocked(commands.savesList).mockImplementation(() => new Promise((r) => answers.push(r)) as never);
    saves.selected = "ironman";
    await saves.loadDetail("ironman");
    // A delete invalidates twice; the first answer is out of date and is dropped.
    saves.handle({ type: "invalidated", scope: "saves" });
    saves.handle({ type: "invalidated", scope: "saves" });
    answers[0]({ status: "ok", data: slots });
    await new Promise((r) => setTimeout(r));
    expect(saves.detail.has("ironman")).toBe(true);
    answers[1]({ status: "ok", data: [slots[0]] });
    await vi.waitFor(() => expect(saves.detail.size).toBe(0));
    expect(saves.current).toBe("default");
  });

  it("clone_selects_returned_id", async () => {
    vi.mocked(commands.saveClone).mockImplementation(() =>
      ok({ id: "ironman-2", name: "Ironman", created_at: "", last_played_at: null }),
    );
    await saves.clone("default", "Ironman");
    // "ironman" is taken, so the requested id gets a suffix; the store selects what the backend returned.
    expect(commands.saveClone).toHaveBeenCalledWith("default", "ironman-2", "Ironman");
    expect(saves.selected).toBe("ironman-2");
  });
});

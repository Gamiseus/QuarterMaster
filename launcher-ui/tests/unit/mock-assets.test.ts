import { beforeEach, describe, expect, it } from "vitest";
import type { FixDraft, ModProfile } from "../../src/lib/bindings";
import * as assets from "../../src/lib/mock/assets";
import { profileDocs } from "../../src/lib/mock/fixtures";
import * as ledger from "../../src/lib/mock/ledger";
import { state } from "../../src/lib/mock/state";
import { choiceDraft, groupChosenBy, previewLines, winnerItems } from "../../src/lib/patches/assets";

let p: ModProfile;

beforeEach(() => {
  state.init = { assetOverlaps: true, twoFactions: true };
  p = structuredClone({ ...profileDocs.default, fixes: [], fixes_version: 1 });
});

const names: Record<string, string> = { soundswap: "SoundSwap", voicepack: "VoicePack" };
const modName = (id: string) => names[id] ?? id;
const draft = (key: string, winner: string): FixDraft => choiceDraft(key, winner);

describe("asset view texts", () => {
  it("offers each source, and the game only when it has the file", () => {
    expect(winnerItems(["soundswap", "voicepack"], true, modName).map((i) => i.label)).toEqual([
      "Last loaded wins",
      "SoundSwap",
      "VoicePack",
      "The game's own files",
    ]);
    expect(winnerItems(["voicepack"], false, modName).map((i) => i.value)).toEqual(["", "voicepack"]);
  });

  it("says in the dialog what a choice does", () => {
    expect(previewLines(assets.choicePreview(p, "sounds/garand#", "soundswap"), modName)).toEqual([
      "garand1: SoundSwap instead of VoicePack.",
      "SoundSwap has no file for garand5; it stays as now.",
      "VoicePack leaves out 1 file.",
    ]);
    expect(previewLines(assets.choicePreview(p, "sounds/garand2", "soundswap"), modName)).toEqual([
      "No file changes hands: this only records the choice.",
    ]);
    expect(previewLines(assets.choicePreview(p, "sounds/garand1", "vanilla"), modName)[0]).toBe("garand1: The game instead of VoicePack.");
  });
  it("saves a choice as a compatibility patch, whose choice then decides the file", async () => {
    const { exportFixes, exportPreview } = await import("../../src/lib/mock/compat");
    const { fixtures } = { fixtures: await import("../../src/lib/mock/fixtures") };
    const id = ledger.createFix(p, draft("sounds/garand#", "soundswap"));
    const pre = exportPreview(p, { fix_ids: [id], name: "" });
    expect(pre.refused).toEqual([]);
    expect(pre.equivalence).toEqual({ kind: "equivalent" });
    expect(pre.requires.map((r) => [r.mod_id, r.reasons[0]])).toEqual([
      ["soundswap", "it uses soundswap's files where another mod has the same"],
      ["voicepack", "it leaves out files of voicepack"],
    ]);
    const toml = pre.files.find((f) => f.name === "qm.toml")!.text;
    expect(toml).toContain('# Use soundswap for sounds/garand#\n[[asset_choices]]\nkey = "sounds/garand1"\ngroup = "sounds/garand#"\nwinner = "soundswap"');
    expect(toml).toContain('[asset_choices.leaves_out]\nvoicepack = ["assets/sounds/garand1.wav"]');
    expect(toml.match(/\[\[asset_choices\]\]\n/g)).toHaveLength(1);
    expect(pre.files.find((f) => f.name === "mod.json")!.text).toContain('"asset_choices"');

    const done = exportFixes(p, { fix_ids: [id], name: "" });
    try {
      expect(p.fixes!.some((f) => f.change.kind === "asset_choice")).toBe(false);
      const l = assets.ledgerOf(p);
      const g = l.groups.find((x) => x.key === "sounds/garand#")!;
      const s = g.slots.find((x) => x.key === "sounds/garand1")!;
      expect([s.winner, s.chosen_by, s.choice]).toEqual(["soundswap", done.mod_id, undefined]);
      expect(g.choice).toBeUndefined();
      expect(groupChosenBy(g)).toBe(done.mod_id);
      // The profile's own choice for the file, or for its group, wins.
      ledger.createFix(p, draft("sounds/garand#", "voicepack"));
      const now = assets.ledgerOf(p).groups.find((x) => x.key === "sounds/garand#")!;
      expect(now.slots[0].winner).toBe("voicepack");
      expect(now.slots[0].chosen_by).toBeUndefined();
      expect(groupChosenBy(now)).toBeNull();
    } finally {
      delete assets.COMPAT_ASSET_CHOICES[done.mod_id];
      const at = fixtures.mods.findIndex((m) => m.id === done.mod_id);
      if (at >= 0) fixtures.mods.splice(at, 1);
    }
  });
});

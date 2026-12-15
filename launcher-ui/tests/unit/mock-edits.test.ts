// The mock engine's separate edits on the Halt split.
import { beforeEach, describe, expect, it } from "vitest";
import type { FixChangeDraft, FixDraft, ModProfile } from "../../src/lib/bindings";
import { liveConflicts, profileDocs } from "../../src/lib/mock/fixtures";
import * as ledger from "../../src/lib/mock/ledger";
import {
  addHaltSplitScenario, fileDiffFor, patchDetailFor, previewFor, profileTexts, runsAsFor,
} from "../../src/lib/mock/patchworld";
import { log, state } from "../../src/lib/mock/state";

const FILE = "scripts/halt.lua";
const CONFLICT = `broken-anchor:${FILE}:halt-path`;

const draft = (change: FixChangeDraft): FixDraft => ({ change, label: "", source: "resolver", conflict_id: CONFLICT, option_key: null, approved: null });
const edits = draft({ kind: "apply_as", patch_id: "halt-path", mode: "edits" });

function profile(): ModProfile {
  addHaltSplitScenario();
  return structuredClone(profileDocs.default);
}

/** The file's lines, trimmed, with the mod that wrote each (null: the game's own line). */
function linesOf(p: ModProfile): [string, string | null][] {
  return fileDiffFor(FILE, p)!.result.attributed_lines.map((l) => [l.text.trim(), l.mod_id]);
}

beforeEach(() => {
  state.init = {};
  log.fixes.length = 0;
});

describe("the Halt split in the mock", () => {
  it("the preview of the ApplyAs draft keeps the game's lines and resolves the conflict, then Apply matches it", () => {
    const p = profile();
    const before = profileTexts(p);
    const changes = { add_fixes: [edits], focus_file: FILE };
    const r = previewFor(p, changes, ledger.withFixChanges(p, changes));
    expect(r.resolved).toContain(CONFLICT);
    expect(r.new_conflicts).toEqual([]);
    const shown = r.file!.attributed_lines.map((l) => [l.text.trim(), l.mod_id]);
    expect(shown).toEqual([
      ["function halt(u)", null],
      ["u.tx = u.x", null],
      ["u.ty = u.y", null],
      ["u.path = nil", "ai-tweaks"],
      ["u.goal = nil", "ai-tweaks"],
      ["u.haltTimer = 0", "gcore"],
      ["if u.spamTimer <= 0 then", null],
      ["u.spamTimer = 1", null],
      ["end", null],
      ["end", null],
    ]);
    // The preview wrote nothing.
    expect(profileTexts(p)).toEqual(before);

    ledger.createFix(p, edits);
    expect(linesOf(p)).toEqual(shown);
    expect(liveConflicts(p).some((c) => c.id === CONFLICT)).toBe(false);
    expect(runsAsFor("halt-path", p)).toMatchObject({ asks: "edits", runs_as: "edits", text: "Runs as 2 insertions", edits: { kept: 3, inserted: 2 } });
    expect(patchDetailFor("halt-path", p)?.runs_as?.text).toBe("Runs as 2 insertions");
  });

});

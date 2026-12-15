import { beforeEach, describe, expect, it } from "vitest";
import type { ModProfile } from "../../src/lib/bindings";
import { profileDocs } from "../../src/lib/mock/fixtures";
import * as ledger from "../../src/lib/mock/ledger";
import { previewFor } from "../../src/lib/mock/patchworld";
import { log, state } from "../../src/lib/mock/state";

const CONFLICT = "broken-anchor:scripts/ai.lua:ai-targeting";
const fresh = (over: Partial<ModProfile> = {}): ModProfile => ({ ...structuredClone(profileDocs.default), ...over });
const draft = (conflictId: string | null = CONFLICT) => ({
  change: { kind: "order" as const, rule: { patch: "ai-targeting", before: ["core-targets"], after: [] } },
  label: "Run Targeting before Target picker", source: "resolver" as const, conflict_id: conflictId,
});

beforeEach(() => {
  state.init = {};
  log.fixes.length = 0;
  log.orderRules.length = 0;
});

describe("mock fix ledger", () => {
  it("pause leaves the fix out of the game; previews of drafts save nothing", () => {
    const p = fresh();
    const id = ledger.createFix(p, draft());
    ledger.setPaused(p, id, true);
    expect(p.patch_order).toEqual([]);
    expect(ledger.fixView(p, id).status.state).toBe("paused");
    ledger.setPaused(p, id, false);
    expect(p.patch_order).toHaveLength(1);

    const q = fresh();
    const before = JSON.stringify(q);
    const logged = [...log.fixes];
    const r = previewFor(q, { add_fixes: [draft()] }, ledger.withFixChanges(q, { add_fixes: [draft()] }));
    expect(r.resolved).toContain(CONFLICT);
    expect(JSON.stringify(q)).toBe(before);
    expect(log.fixes).toEqual(logged);
  });

  it("the drifted Disable needs review until it is accepted", () => {
    const p = fresh();
    ledger.seedDriftedFixes(p);
    const [off, order] = ledger.fixesView(p).fixes;
    expect(off.status).toEqual({ state: "needs_review", reasons: ["GMenu changed this patch since you made this fix"] });
    expect(off.drift?.[0]).toMatchObject({ patch_id: "menu-hotkeys", role: "fix", before: { payload: 'keys.mods = "m"' }, after: { payload: 'keys.mods = "o"' } });
    expect(order.status.state).toBe("active");
    expect(p.disabled_patches).toEqual(["menu-hotkeys"]);
    ledger.accept(p, off.id);
    expect(ledger.fixView(p, off.id).status.state).toBe("active");
    expect(ledger.fixView(p, off.id).drift).toBeNull();
  });

});

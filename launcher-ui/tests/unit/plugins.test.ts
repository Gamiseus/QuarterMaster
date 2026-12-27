import { expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({ shown: null as unknown, open: 0, most: 0 }));

// The first call takes the longest, as when a plugin is busy: calls that overlap end turned round.
vi.mock("../../src/lib/bindings", () => ({
  commands: {
    pluginPlace: vi.fn(async (_id: string, place: unknown) => {
      calls.most = Math.max(calls.most, ++calls.open);
      await new Promise((r) => setTimeout(r, place === null ? 1 : 20));
      calls.shown = place;
      calls.open--;
      return { status: "ok", data: null };
    }),
  },
}));

import { plugins } from "../../src/lib/stores/plugins.svelte";

it("leaves a plugin's window where it was put last", async () => {
  const at = (x: number) => ({ x, y: 0, width: 10, height: 10, holes: [] });
  plugins.place("a", at(1));
  plugins.place("a", at(2));
  plugins.place("a", null);
  await vi.waitFor(() => expect(calls.shown).toBe(null));
  expect(calls.most).toBe(1);
  plugins.place("a", at(3));
  await vi.waitFor(() => expect(calls.shown).toEqual(at(3)));
});

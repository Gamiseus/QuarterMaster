import { expect, it } from "vitest";
import { listOf, listText, nudged, numberEdits } from "../../src/lib/engine/inspect";
import { fixed } from "../../src/lib/engine/text";

it("a list's entry with a comma of its own stays one entry", () => {
  const list = ["Yes, always", "No", 'say "hi"'];
  expect(listOf(listText(list))).toEqual(list);
  expect(listOf("a, b,,c ")).toEqual(["a", "b", "c"]);
});

it("a step starts at the game's number, and one taken off stays one put on or off", () => {
  expect(nudged("", 1, [21, 45], true)).toBe("22");
  expect(nudged("-5", 10, 100, true)).toBe("+5");
  expect(nudged("-1", 1, 100, true)).toBe("+0");
  expect(nudged("+2", -10, 100, true)).toBe("-8");
  expect(nudged("x1.2", 1, 100, true)).toBe("x1.3");
});

it("a number taken off one that has no table for that is worked out from the game's", () => {
  const row = { key: "recoil", field: { key: "recoil", kind: "number" as const, help: "" }, set: true, add: false, scale: false };
  const stats = (text: string, game?: number) => numberEdits(row, text, game)?.at(-1);
  expect(stats("-1", 10)).toEqual({ key: ["stats", "recoil"], value: 9 });
  expect(stats("+25", 10)).toEqual({ key: ["stats", "recoil"], value: 35 });
  expect(numberEdits({ ...row, add: true }, "-1", 10)?.at(-1)).toEqual({ key: ["add", "recoil"], value: -1 });
});

it("a repair changes its line only where the word stands there once", () => {
  expect(fixed("a = 1\ndamge = 2\n", 2, "damge", "damage")).toBe("a = 1\ndamage = 2\n");
  expect(fixed("x x\n", 1, "x", "y")).toBe("x x\n");
  expect(fixed("x\n", null, "x", "y")).toBe("x\n");
});

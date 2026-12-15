import { describe, expect, it } from "vitest";
import { stableJson } from "../../src/lib/json";

describe("stableJson", () => {
  it("ignores key order at every level", () => {
    expect(stableJson({ b: 1, a: { d: [2, { y: 1, x: 0 }], c: null } })).toBe(stableJson({ a: { c: null, d: [2, { x: 0, y: 1 }] }, b: 1 }));
  });

  it("keeps array order and distinguishes different values", () => {
    expect(stableJson([1, 2])).not.toBe(stableJson([2, 1]));
    expect(stableJson({ a: 1 })).not.toBe(stableJson({ a: 2 }));
    expect(stableJson(undefined)).toBe(JSON.stringify(undefined));
  });
});

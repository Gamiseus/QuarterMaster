import { beforeEach, describe, expect, it } from "vitest";
import { lineMatcher } from "../../src/lib/mock/patchworld";
import { log, state } from "../../src/lib/mock/state";

beforeEach(() => {
  state.init = {};
  log.fixes.length = 0;
});

describe("mock exact copies", () => {
  it("matches like the engine: indentation aside, `*` and `?` as wildcards unless exact", () => {
    expect(lineMatcher("local a = x * y")("  local a = x + y")).toBe(true);
    expect(lineMatcher("local a = x * y", true)("local a = x + y")).toBe(false);
    expect(lineMatcher("local a = x * y", true)("local a = x * y ")).toBe(true);
    expect(lineMatcher("f(?)")("f(1)")).toBe(true);
    expect(lineMatcher("f(?)")("f(12)")).toBe(false);
    expect(lineMatcher("a.b[1]")("a.b[1]")).toBe(true);
    expect(lineMatcher("a.b[1]*")("aXb[1]")).toBe(false);
  });
});

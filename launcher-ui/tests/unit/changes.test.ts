import { describe, expect, it } from "vitest";
import { changesOf, takeBack } from "../../src/lib/engine/changes";

describe("what is not saved", () => {
  it("putting every place back gives the saved text", () => {
    let seed = 7;
    const r = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
    for (let round = 0; round < 200; round++) {
      const before = Array.from({ length: r(30) }, () => `l${r(6)}`);
      const after = [...before];
      for (let e = r(8); e > 0; e--) r(2) ? after.splice(r(after.length + 1), 0, `n${r(6)}`) : after.splice(r(after.length + 1), 1);
      let text = after.join("\n");
      for (const c of changesOf(before.join("\n"), text).reverse()) text = takeBack(text, c);
      expect(text).toBe(before.join("\n"));
    }
  });
});

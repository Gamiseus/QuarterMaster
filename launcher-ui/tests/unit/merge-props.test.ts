import { describe, expect, it, vi } from "vitest";
import { mergeProps } from "../../src/components/ui";

describe("mergeProps", () => {
  it("runs both handlers in order, later values win, symbol keys stay", () => {
    const calls: string[] = [];
    const attach = Symbol("attachment");
    const merged = mergeProps(
      { onclick: () => calls.push("bits"), id: "a", [attach]: "ref" },
      { onclick: () => calls.push("mine"), id: "b", "data-testid": "t", title: undefined },
    );
    (merged.onclick as (e: Event) => void)(new Event("click"));
    expect(calls).toEqual(["bits", "mine"]);
    expect(merged.id).toBe("b");
    expect(merged["data-testid"]).toBe("t");
    expect(merged[attach]).toBe("ref");
    expect("title" in merged).toBe(false);
  });

  it("stops after a handler that prevents the default", () => {
    const later = vi.fn();
    const merged = mergeProps({ onkeydown: (e: Event) => e.preventDefault() }, { onkeydown: later });
    (merged.onkeydown as (e: Event) => void)(new Event("keydown", { cancelable: true }));
    expect(later).not.toHaveBeenCalled();
  });
});

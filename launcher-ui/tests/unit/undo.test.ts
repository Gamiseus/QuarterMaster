import { describe, expect, it } from "vitest";
import { UndoStack } from "../../src/lib/modlist/undo";

describe("UndoStack", () => {
  it("push, undo, redo round trip", () => {
    const u = new UndoStack<string>();
    expect(u.canUndo).toBe(false);
    u.push("v1");
    u.push("v2");
    expect(u.canUndo).toBe(true);
    expect(u.undo("v3")).toBe("v2");
    expect(u.canRedo).toBe(true);
    expect(u.undo("v2")).toBe("v1");
    expect(u.undo("v1")).toBeNull();
    expect(u.redo("v1")).toBe("v2");
    expect(u.redo("v2")).toBe("v3");
    expect(u.redo("v3")).toBeNull();
    expect(u.canRedo).toBe(false);
  });

  it("limit 50 drops the oldest", () => {
    const u = new UndoStack<number>();
    for (let i = 0; i < 51; i++) u.push(i);
    let current = 51;
    const seen: number[] = [];
    for (let r = u.undo(current); r !== null; r = u.undo(current)) {
      seen.push(r);
      current = r;
    }
    expect(seen).toHaveLength(50);
    expect(seen[0]).toBe(50);
    expect(seen[49]).toBe(1);
  });

  it("push after undo clears redo", () => {
    const u = new UndoStack<string>();
    u.push("a");
    u.undo("b");
    expect(u.canRedo).toBe(true);
    u.push("c");
    expect(u.canRedo).toBe(false);
    expect(u.redo("d")).toBeNull();
  });

  it("clear empties both stacks", () => {
    const u = new UndoStack<string>();
    u.push("a");
    u.undo("b");
    u.clear();
    expect(u.canUndo).toBe(false);
    expect(u.canRedo).toBe(false);
  });
});

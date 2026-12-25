import { describe, expect, it } from "vitest";
import type { AttributedCodeLine, PatchExecutionRecord } from "../../src/lib/bindings";
import { alignRows, changeIndices, collapse, type DiffRow } from "../../src/lib/patches/diff";

/** Patched lines: plain strings are untouched, `[text, patch]` came from a patch of mod `m-<patch>`. */
function patched(lines: (string | [string, string])[]): AttributedCodeLine[] {
  return lines.map((l, i) => {
    const [text, patch] = typeof l === "string" ? [l, null] : l;
    return {
      line_number: i + 1,
      text,
      mod_id: patch ? `m-${patch}` : null,
      patch_id: patch,
      patch_name: patch,
    };
  });
}

function record(patch: string, start: number, end: number): PatchExecutionRecord {
  return {
    patch_id: patch, patch_name: patch, mod_id: `m-${patch}`, source_file: "", target_file: "main.lua",
    patch_type: "pattern", priority: 50, matched_count: 1, expected_count: 1, on_failure: "warn",
    status: "applied", warnings: [], regions: [{ start_line: start, end_line: end }],
  };
}

const brief = (rows: DiffRow[]) =>
  rows.map((r) => `${r.kind}:${r.left?.text ?? ""}|${r.right?.text ?? ""}${r.patch ? `@${r.patch}` : ""}`);

describe("alignRows", () => {
  it("align_insert_replace_remove", () => {
    const original = ["a", "b", "c", "d", "e"];
    const lines = patched(["a", ["x", "p1"], "b", ["C2", "p2"], "d"]);
    const rows = alignRows(original, lines, [record("p1", 2, 2), record("p2", 4, 4), record("p3", 6, 5)], 5);
    expect(brief(rows)).toEqual([
      "same:a|a",
      "added:|x@p1",
      "same:b|b",
      "replaced:c|C2@p2",
      "same:d|d",
      "removed:e|@p3",
    ]);
    expect(rows[3].left?.n).toBe(3);
    expect(rows[3].right?.n).toBe(4);
    expect(rows[3].mod).toBe("m-p2");
  });

});

describe("collapse", () => {
  const rows: DiffRow[] = Array.from({ length: 20 }, (_, i) =>
    i === 10
      ? { kind: "added", right: { n: i + 1, text: "new" }, patch: "p", mod: "m" }
      : { kind: "same", left: { n: i + 1, text: `${i}` }, right: { n: i + 1, text: `${i}` } },
  );

  it("collapse_keeps_context_and_folds", () => {
    const shown = collapse(rows, 3);
    expect(shown[0]).toEqual({ kind: "fold", start: 0, end: 7 });
    expect(shown.slice(1, 8).map((r) => r.kind)).toEqual(["same", "same", "same", "added", "same", "same", "same"]);
    expect(shown[8]).toEqual({ kind: "fold", start: 14, end: 20 });
    expect(shown).toHaveLength(9);
  });

  it("change_indices_jump_order", () => {
    const two: DiffRow[] = [
      { kind: "same", left: { n: 1, text: "a" }, right: { n: 1, text: "a" } },
      { kind: "added", right: { n: 2, text: "x" } },
      { kind: "added", right: { n: 3, text: "y" } },
      { kind: "same", left: { n: 2, text: "b" }, right: { n: 4, text: "b" } },
      { kind: "removed", left: { n: 3, text: "c" } },
    ];
    expect(changeIndices(two)).toEqual([1, 4]);
    expect(changeIndices(collapse(rows, 3))).toEqual([4]);
  });
});


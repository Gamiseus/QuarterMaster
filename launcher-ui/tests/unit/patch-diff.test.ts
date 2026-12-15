import { describe, expect, it } from "vitest";
import type { AttributedCodeLine, PatchExecutionRecord } from "../../src/lib/bindings";
import { alignRows, changeIndices, collapse, type DiffRow } from "../../src/lib/patches/diff";
import { assignModColours, modColour } from "../../src/lib/patches/colors";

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

  it("rebuilds lines the simulation left out from the original file", () => {
    // Over 1,200 lines the simulation keeps only patched lines and 4 lines around them.
    const original = Array.from({ length: 30 }, (_, i) => `line ${i + 1}`);
    const kept = patched(original.slice(0, 30)).filter((l) => l.line_number >= 11 && l.line_number <= 19);
    kept.splice(4, 1, { line_number: 15, text: "changed", mod_id: "m-p", patch_id: "p", patch_name: "p" });
    const rows = alignRows(original, kept, [], 30);
    expect(rows).toHaveLength(30);
    expect(brief(rows)[0]).toBe("same:line 1|line 1");
    expect(brief(rows)[14]).toBe("replaced:line 15|changed@p");
    expect(rows[29].right).toEqual({ n: 30, text: "line 30" });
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

  it("expanding a fold shows its rows", () => {
    const shown = collapse(rows, 3, new Set([0]));
    expect(shown).toHaveLength(15);
    expect(shown[0].kind).toBe("same");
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

describe("mod colours", () => {
  it("colors_stable_per_mod", () => {
    const a = assignModColours(["gcore", "tactical-hud", "ai-tweaks"]);
    const b = assignModColours(["ai-tweaks", "gcore", "tactical-hud", "gcore"]);
    expect([...a.entries()].sort()).toEqual([...b.entries()].sort());
    expect(new Set(a.values()).size).toBe(3);
    const many = assignModColours(Array.from({ length: 10 }, (_, i) => `mod${i}`));
    expect([...many.values()].every((n) => n >= 1 && n <= 8)).toBe(true);
    expect(new Set([...many.values()]).size).toBe(8);
    expect(modColour(3)).toBe("var(--qm-attr-3)");
  });
});

describe("long changes", () => {
  const added = (n: number, patch: string): DiffRow[] =>
    Array.from({ length: n }, (_, i) => ({ kind: "added" as const, right: { n: i + 1, text: `line ${i}` }, mod: `m-${patch}`, patch }));

  it("shows the head of a very long change and folds the rest until asked", () => {
    const rows: DiffRow[] = [{ kind: "same", left: { n: 1, text: "a" }, right: { n: 1, text: "a" } }, ...added(500, "big")];
    const shown = collapse(rows);
    const fold = shown.at(-1)!;
    expect(shown).toHaveLength(1 + 24 + 1);
    expect(fold).toEqual({ kind: "fold", start: 25, end: 501, changed: true, mod: "m-big", patch: "big" });
    // One change still, for Next and Previous.
    expect(changeIndices(shown)).toEqual([1]);
    expect(collapse(rows, 3, new Set([25]))).toHaveLength(501);
  });

  it("leaves an ordinary change whole, and folds each patch's long run on its own", () => {
    expect(collapse(added(60, "p")).some((r) => r.kind === "fold")).toBe(false);
    const two = collapse([...added(100, "a"), ...added(100, "b")]);
    expect(two.filter((r) => r.kind === "fold")).toHaveLength(2);
  });
});

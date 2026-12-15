import { describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { AttributedCodeLine, FileDiff } from "../../src/lib/bindings";
import DiffView from "../../src/screens/mods/patches/DiffView.svelte";

/** A 2,000-line file with one inserted line near the top and one replaced line near the end. */
function bigDiff(): FileDiff {
  const original = Array.from({ length: 2000 }, (_, i) => `line ${i + 1}`);
  const lines: AttributedCodeLine[] = original.map((text, i) => ({ line_number: i + 1, text, mod_id: null, patch_id: null, patch_name: null }));
  lines.splice(100, 0, { line_number: 0, text: "inserted", mod_id: "hud", patch_id: "hud:1", patch_name: "Overlay" });
  lines[1900] = { line_number: 0, text: "rewritten", mod_id: "ai", patch_id: "ai:1", patch_name: "Targeting" };
  lines.forEach((l, i) => (l.line_number = i + 1));
  return {
    original_lines: original,
    result: {
      target_file: "main.lua",
      mods_touching: ["hud", "ai"],
      records: [],
      attributed_lines: lines,
      original_line_count: 2000,
      patched_line_count: 2001,
    },
  };
}

describe("DiffView", () => {
  it("diff_view_next_change_scrolls", async () => {
    const user = userEvent.setup();
    const { container } = render(DiffView, { diff: bigDiff(), modNames: { hud: "Tactical HUD", ai: "AI Tweaks" } });
    const status = screen.getByRole("status");
    expect(status.textContent).toContain("2 changes");

    await user.click(screen.getByRole("button", { name: "Next change" }));
    expect(status.textContent).toContain("Change 1 of 2");
    await waitFor(() => expect(container.querySelector(".row.added")?.textContent).toContain("inserted"));

    await user.click(screen.getByRole("button", { name: "Next change" }));
    expect(status.textContent).toContain("Change 2 of 2");
    await waitFor(() => expect(container.querySelector(".row.replaced")?.textContent).toContain("rewritten"));
    expect(container.querySelector(".row.replaced")?.textContent).toContain("AI Tweaks");

    // Keyboard: P goes back.
    const view = screen.getByRole("region", { name: "Changes in main.lua" });
    view.focus();
    await user.keyboard("p");
    expect(status.textContent).toContain("Change 1 of 2");
  });

  it("unified mode lists a replaced line as removed then added", async () => {
    const user = userEvent.setup();
    const { container } = render(DiffView, { diff: bigDiff() });
    await user.click(screen.getByRole("button", { name: "Unified" }));
    await user.click(screen.getByRole("button", { name: "Next change" }));
    await user.click(screen.getByRole("button", { name: "Next change" }));
    await waitFor(() => expect(container.querySelector(".row.removed")?.textContent).toContain("line 1900"));
    const added = [...container.querySelectorAll(".row.added")].map((r) => r.textContent);
    expect(added.some((t) => t?.includes("rewritten"))).toBe(true);
  });

  it("a fold expands to show the hidden lines", async () => {
    const user = userEvent.setup();
    const { container } = render(DiffView, { diff: bigDiff() });
    const fold = screen.getAllByRole("button", { name: /unchanged lines/ })[0];
    expect(fold.textContent).toContain("97 unchanged lines");
    await user.click(fold);
    await waitFor(() => expect(container.querySelector('[data-index="0"]')?.textContent).toContain("line 1"));
  });
});

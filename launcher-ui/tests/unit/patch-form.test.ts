import { afterEach, describe, expect, it } from "vitest";
import { cleanup, screen } from "@testing-library/svelte";
import PatchForm from "../../src/screens/modengine/studio/PatchForm.svelte";
import { emptyDraft, studio } from "../../src/lib/stores/studio.svelte";
import { renderWithTooltips } from "./harness/render";

const indent = () => screen.getByRole<HTMLInputElement>("checkbox", { name: "Match the game's indentation" }).checked;

describe("the Patch Studio's form", () => {
  afterEach(() => studio.reset());

  it("shows a pattern patch without match_indent as the loader takes it: off", () => {
    studio.draft = { ...emptyDraft("pattern"), match_indent: null };
    const { unmount } = renderWithTooltips(PatchForm);
    expect(indent()).toBe(false);
    unmount();
    // A new patch has it on, and writes so.
    studio.draft = emptyDraft("pattern");
    renderWithTooltips(PatchForm);
    expect(indent()).toBe(true);
    cleanup();
  });
});

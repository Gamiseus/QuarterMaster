import { expect, test, type Page } from "./fixtures";

/** The mock's pending update shows a toast that stays until dismissed; it covers the corner. */
async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await expect(ready).toHaveCount(0);
}

async function openAssets(page: Page, init: Record<string, unknown>) {
  await page.addInitScript((i) => (window.__qmMockInit = i), init);
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await dismissReady(page);
  await page.getByRole("tab", { name: "Patches" }).first().click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Assets" }).click();
}

test.describe("asset overlaps", () => {
  test("nothing overlaps by default", async ({ page }) => {
    await openAssets(page, {});
    await expect(page.getByRole("region", { name: "Assets" })).toContainText("No overlapping files");
  });

  test("a group winner is picked through a dialog and shows under Fixes", async ({ page }) => {
    await openAssets(page, { assetOverlaps: true });
    const garand = page.getByRole("region", { name: "sounds/garand 1-4" });
    await expect(garand).toContainText("soundswap 2 of 4; voicepack 1 of 4, plus 1 more");
    await expect(garand).toContainText("Used now: a mix; see the files.");
    await expect(garand).toContainText("soundswap has 2 of the game's 4; it has no file for the other 2.");

    // The files, with who wins each now.
    await garand.getByRole("button", { name: "Show the 3 files" }).click();
    const rows = garand.getByTestId("asset-slot");
    await expect(rows).toHaveCount(3);
    await expect(rows.nth(0)).toContainText("garand1");
    await expect(rows.nth(0)).toContainText("soundswap, then voicepack");
    await expect(rows.nth(2)).toContainText("Number 5 is not one of the game's 4");

    // Cancel changes nothing.
    const winner = garand.getByRole("combobox", { name: "Winner for sounds/garand 1-4" });
    await winner.click();
    await page.getByRole("option", { name: "soundswap" }).click();
    let dialog = page.getByRole("dialog", { name: "Use soundswap for sounds/garand 1-4?" });
    await expect(dialog.getByTestId("asset-choice-changes")).toContainText("garand1: soundswap instead of voicepack.");
    await expect(dialog.getByTestId("asset-choice-changes")).toContainText("soundswap has no file for garand5; it stays as now.");
    await expect(dialog.getByTestId("asset-choice-changes")).toContainText("voicepack leaves out 1 file.");
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(winner).toContainText("Last loaded wins");

    // Apply.
    await winner.click();
    await page.getByRole("option", { name: "soundswap" }).click();
    dialog = page.getByRole("dialog", { name: "Use soundswap for sounds/garand 1-4?" });
    await dialog.getByRole("button", { name: "Use it" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(winner).toContainText("soundswap");
    await expect(rows.nth(0)).toContainText("soundswap");
    await expect(rows.nth(2)).toContainText("soundswap has no file here, so voicepack is used.");

    // It is a fix like any other.
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Fixes" }).click();
    await expect(page.getByRole("region", { name: "Fixes" })).toContainText("Use soundswap for sounds/garand#");

    // And it can be taken back from the Assets view.
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Assets" }).click();
    const again = page.getByRole("region", { name: "sounds/garand 1-4" }).getByRole("combobox", { name: "Winner for sounds/garand 1-4" });
    await again.click();
    await page.getByRole("option", { name: "Last loaded wins" }).click();
    const stop = page.getByRole("dialog", { name: "Stop choosing for sounds/garand 1-4?" });
    await stop.getByRole("button", { name: "Stop choosing" }).click();
    await expect(stop).toHaveCount(0);
    await expect(again).toContainText("Last loaded wins");
    await expect(page.getByRole("region", { name: "sounds/garand 1-4" })).toContainText("Used now: a mix");
  });

  test("a mod can be chosen over a faction for one file", async ({ page }) => {
    await openAssets(page, { assetOverlaps: true });
    const sprites = page.getByRole("region", { name: "sprites", exact: true });
    await expect(sprites).toContainText("Used now: Faction example_army.");
    await sprites.getByRole("button", { name: "Show the file" }).click();
    await expect(sprites.getByTestId("asset-slot")).toContainText("soundswap's image is 64x48; the game's is 32x48");
    await sprites.getByRole("combobox", { name: "Winner for allied_idle (sprites/allied_idle)" }).click();
    await page.getByRole("option", { name: "soundswap" }).click();
    const dialog = page.getByRole("dialog", { name: "Use soundswap for allied_idle?" });
    await expect(dialog.getByTestId("asset-choice-changes")).toContainText("allied_idle: soundswap instead of Faction example_army.");
    await expect(dialog.getByTestId("asset-choice-changes")).toContainText("Faction example_army leaves out 1 file.");
    await dialog.getByRole("button", { name: "Use it" }).click();
    await expect(sprites).toContainText("Used now: soundswap.");
  });

  test("the faction picker shows only when two factions replace one side", async ({ page }) => {
    await openAssets(page, { twoFactions: true });
    const picker = page.getByRole("region", { name: "Faction for the Allies" });
    await expect(picker).toContainText("2 factions replace the Allies");
    await expect(picker).toContainText("Runs now: Example Army.");
    await picker.getByRole("combobox", { name: "Faction for the Allies" }).click();
    await page.getByRole("option", { name: /Other Army/ }).click();
    await expect(picker).toContainText("Runs now: Other Army.");
    await expect(picker.getByRole("combobox", { name: "Faction for the Allies" })).toContainText("Other Army");
  });

  test("no faction picker with one faction per side", async ({ page }) => {
    await openAssets(page, { assetOverlaps: true });
    await expect(page.getByTestId("faction-picker")).toHaveCount(0);
  });
});

import { expect, test, type Page } from "./fixtures";

/** The mock's pending update shows a toast that stays until dismissed; it covers the corner. */
async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await expect(ready).toHaveCount(0);
}

/** Starts with a working order fix from a conflict (and a drifted Disable), on the Fixes view. */
async function openFixes(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "AI Tweaks" })).toBeVisible();
  await dismissReady(page);
  await page.getByRole("tab", { name: "Patches" }).first().click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Fixes" }).click();
  return page.getByRole("region", { name: "Fixes" });
}

const RULE = "Run Targeting before Target picker";

test.describe("save as compatibility patch", () => {
  test("saves a fix as a mod with the same game code, then undoes it", async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { driftedFix: true }));
    const fixes = await openFixes(page);
    await fixes.getByRole("article", { name: RULE }).getByRole("button", { name: "Save as compatibility patch..." }).click();
    const dialog = page.getByRole("dialog", { name: "Save as compatibility patch" });
    await expect(dialog.getByText("Same game code as now")).toBeVisible();
    await expect(dialog.getByRole("list", { name: "Compatibility patch" })).toContainText("compat_ai_tweaks_gcore");
    await expect(dialog.getByRole("list", { name: "Requires" })).toContainText("GCore 1.4.0 or newer (it runs a patch before or after GCore's patch)");
    await expect(dialog.getByRole("list", { name: "Fixes it includes" })).toHaveText(RULE);

    const name = dialog.getByRole("textbox", { name: "Name" });
    await expect(name).toHaveValue("Compatibility patch for AI Tweaks and GCore");
    await name.fill("Targeting fix");
    await name.press("Tab");
    await dialog.getByText("qm.toml").click();
    await expect(dialog.getByLabel("qm.toml")).toContainText("# Targeting fix");

    await dialog.getByRole("button", { name: "Save compatibility patch" }).click();
    await expect(dialog).toBeHidden();
    const toast = page.locator(".toast", { hasText: "Saved to your mod library. It replaces this fix in this profile." });
    await expect(toast).toBeVisible();
    await expect(fixes.getByRole("article", { name: RULE })).toHaveCount(0);
    expect(await page.evaluate(() => window.__qmMockLog?.compatExports)).toEqual(["compat_ai_tweaks_gcore"]);

    // The mod is in the library and turned on.
    await page.getByRole("tab", { name: "Installed" }).click();
    await expect(page.getByRole("row", { name: "Targeting fix" })).toBeVisible();

    // Undo asks first, here on the Installed tab too.
    await toast.getByRole("button", { name: "Undo" }).click();
    const ask = page.getByRole("dialog", { name: 'Undo "Saved as compatibility patch Targeting fix"?' });
    await expect(ask.getByText("The game code does not change.")).toBeVisible();
    await expect(ask.getByRole("list", { name: "Brought back" })).toHaveText(RULE);
    await expect(ask).toContainText("Turns off: Targeting fix.");
    await ask.getByRole("button", { name: "Undo" }).click();
    await expect(ask).toBeHidden();
    await expect(page.locator(".toast", { hasText: "Your fixes are back." })).toBeVisible();
    await page.getByRole("tab", { name: "Patches" }).first().click();
    await expect(fixes.getByRole("article", { name: RULE })).toContainText("Working");
  });

  test("undoing an export over a newer fix asks how, with a preview of each way", async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { exportClash: true }));
    const fixes = await openFixes(page);
    const NEWER = "Run Targeting after Target picker";
    await expect(fixes.getByRole("article", { name: NEWER })).toContainText("Working");
    const step = fixes.getByRole("list", { name: "Saved as compatibility patches" }).getByRole("article", { name: 'Saved as compatibility patch "Targeting fix"' });
    await step.getByRole("button", { name: "Undo..." }).click();

    const ask = page.getByRole("dialog", { name: 'Undo "Saved as compatibility patch Targeting fix"?' });
    await expect(ask.getByText("Fixes made since change the same patches:")).toBeVisible();
    await expect(ask.getByRole("list", { name: "Made since" })).toContainText(NEWER);
    const pause = ask.getByRole("radio", { name: "Pause the newer fixes and bring yours back" });
    // The summary carries the outcome changes too: the order flips back, so the other patch misses.
    await expect(pause).toHaveAccessibleDescription("Also: Target picker no longer finds its line; Targeting applies. Changes 1 file: scripts/ai.lua.");
    await expect(ask.getByRole("radio", { name: "Bring yours back paused" })).toHaveAccessibleDescription("The game code does not change.");
    const undo = ask.getByRole("button", { name: "Undo" });
    await expect(undo).toBeDisabled();
    await pause.click();
    await undo.click();
    await expect(ask).toBeHidden();
    await expect(page.locator(".toast", { hasText: "Your fixes are back." })).toBeVisible();
    await expect(fixes.getByRole("article", { name: RULE })).toContainText("Working");
    await expect(fixes.getByRole("article", { name: NEWER })).toContainText("Paused");
    await expect(fixes.getByRole("list", { name: "Saved as compatibility patches" })).toHaveCount(0);
  });

  test("a result that differs cannot be saved", async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { driftedFix: true, exportDiffers: true }));
    const fixes = await openFixes(page);
    await fixes.getByRole("article", { name: RULE }).getByRole("button", { name: "Save as compatibility patch..." }).click();
    const dialog = page.getByRole("dialog", { name: "Save as compatibility patch" });
    await expect(dialog.getByText("Changes the game code")).toBeVisible();
    await expect(dialog).toContainText("these files would change: scripts/ai.lua");
    await expect(dialog.getByRole("button", { name: "Save compatibility patch" })).toBeDisabled();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(dialog).toBeHidden();
    expect(await page.evaluate(() => window.__qmMockLog?.compatExports)).toEqual([]);
  });
});

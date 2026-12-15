import { expect, test, type Page } from "./fixtures";

async function boot(page: Page, init: Record<string, unknown> = {}) {
  await page.addInitScript((i) => {
    window.__qmMockInit = i as never;
  }, init);
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

async function openMod(page: Page, mod = /Field Radio/) {
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: mod }).click();
  await expect(page.getByRole("tab", { name: "qm.toml" })).toBeVisible();
}

const testPanel = (page: Page) => page.getByRole("region", { name: "Test run" });

test("Test in game runs the mod with what it requires, and an error in its code opens the file", async ({ page }) => {
  await boot(page);
  await openMod(page);
  await page.getByRole("button", { name: "Test in game" }).click();
  await expect(testPanel(page)).toContainText("Runs Field Radio with 1 required mod; 3 other mods are off for the run.");
  const trials = await page.evaluate(() => window.__qmMockLog?.trials ?? []);
  expect(trials.at(-1)).toMatchObject({ label: "Test of Field Radio", changes: { disable_mods: ["gcore", "tactical-hud", "ai-tweaks"] } });
  const link = testPanel(page).getByRole("button", { name: "Mods/field_radio/includes/radio.lua:4" });
  await link.click();
  await expect(page.getByRole("tab", { name: "radio.lua" })).toHaveAttribute("aria-selected", "true");
  await testPanel(page).getByRole("button", { name: "Hide" }).click();
  await expect(testPanel(page)).toHaveCount(0);
});

test("a test that cannot run says why and offers the fix", async ({ page }) => {
  await boot(page, { testOff: true });
  await openMod(page);
  await page.getByRole("button", { name: "Test in game" }).click();
  await expect(testPanel(page)).toContainText("Field Radio is off in the active profile.");
  await expect(testPanel(page).getByRole("button", { name: "Turn it on" })).toBeVisible();
  expect(await page.evaluate(() => window.__qmMockLog?.trials.length ?? 0)).toBe(0);

  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Squad Settings/ }).click();
  await page.getByRole("button", { name: "Test in game" }).click();
  await expect(testPanel(page)).toContainText("The library has no copy of SquadSettings.");
  await expect(testPanel(page).getByRole("button", { name: "Sync now" })).toBeVisible();
});

test("a test with unsaved edits asks to save first", async ({ page }) => {
  await boot(page);
  await openMod(page);
  await page.getByRole("textbox", { name: "Editing qm.toml" }).click();
  await page.keyboard.press("Control+End");
  await page.keyboard.type("# note");
  await page.getByRole("button", { name: "Test in game" }).click();
  const dialog = page.getByRole("dialog", { name: "Save your changes?" });
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(await page.evaluate(() => window.__qmMockLog?.trials.length ?? 0)).toBe(0);
  await page.getByRole("button", { name: "Test in game" }).click();
  await dialog.getByRole("button", { name: "Save all" }).click();
  await expect(testPanel(page)).toBeVisible();
  expect(await page.evaluate(() => window.__qmMockLog?.trials.length ?? 0)).toBe(1);
});

test("the Release view raises the version, writes the changelog, packs and opens the release page", async ({ page }) => {
  await boot(page);
  await openMod(page);
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Release" }).click();
  const view = page.getByRole("region", { name: "Release" });
  await expect(view).toContainText("Now 0.2.0.");
  await view.getByRole("button", { name: "Feature: 0.3.0" }).click();
  await view.getByRole("textbox", { name: /What changed/ }).fill("Longer radio range\nQuieter radio");
  await view.getByRole("button", { name: "Write version and changelog" }).click();
  await expect(view).toContainText("Now 0.3.0.");
  await expect(view.getByText("Written")).toBeVisible();

  const open = view.getByRole("button", { name: "Open new release page" });
  await expect(open).toBeDisabled();
  await view.getByRole("button", { name: "Check and pack" }).click();
  await expect(view).toContainText("FieldRadio.zip (0.3.0)");
  await open.click();
  const urls = await page.evaluate(() => window.__qmMockLog?.openedUrls ?? []);
  const url = new URL(urls.at(-1) ?? "");
  expect(url.pathname).toBe("/you/field-radio/releases/new");
  expect(url.searchParams.get("tag")).toBe("v0.3.0");
  expect(url.searchParams.get("body")).toBe("- Longer radio range\n- Quieter radio");
  // Field Radio has no [publish] table: the listing text is offered.
  await expect(view.getByText("[publish]")).toBeVisible();

  // The new version is in the files.
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Files" }).click();
  await expect(page.getByRole("textbox", { name: "Editing qm.toml" })).toContainText('version = "0.3.0"');
});

test("a failing check packs nothing and says why", async ({ page }) => {
  await boot(page, { packFails: true });
  await openMod(page);
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Release" }).click();
  const view = page.getByRole("region", { name: "Release" });
  await view.getByRole("button", { name: "Check and pack" }).click();
  await expect(view.getByRole("note").filter({ hasText: "Not packed" })).toContainText("had 0 matches");
  await expect(view.getByRole("button", { name: "Open new release page" })).toBeDisabled();
});

test("after a test the save can be put back", async ({ page }) => {
  await boot(page);
  await openMod(page);
  await page.getByRole("button", { name: "Test in game" }).click();
  const panel = page.getByRole("region", { name: "Test run" });
  await expect(panel).toContainText("Debug mode is off");
  await expect(panel).toContainText("The save was backed up before the test.");
  await panel.getByRole("button", { name: "Put the save back" }).click();
  await panel.getByRole("button", { name: "Put the save back" }).click();
  await expect(panel).toContainText("The save is back to how it was before the test.");
});

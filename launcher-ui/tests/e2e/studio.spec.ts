import { expect, test, type Page } from "./fixtures";

async function boot(page: Page, init: Record<string, unknown> = {}) {
  await page.addInitScript((i) => {
    window.__qmMockInit = i as never;
  }, init);
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

async function openStudio(page: Page, mod = /Field Radio/) {
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: mod }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Patch Studio" }).click();
  await expect(page.getByRole("region", { name: "Patch Studio" })).toBeVisible();
}

async function pickFile(page: Page, path: string) {
  await page.getByRole("combobox", { name: "Game file" }).click();
  await page.getByRole("option", { name: new RegExp(`^${path.replace(/[.]/g, "\\.")}`) }).click();
  await expect(page.getByRole("textbox", { name: `Game file ${path}` })).toBeVisible();
}

/** Clicks line `n` of the game file pane; with shift, extends the choice to it. */
async function clickLine(page: Page, n: number, shift = false) {
  const line = page.getByRole("textbox", { name: /^Game file / }).locator(".cm-line").nth(n - 1);
  await line.click({ modifiers: shift ? ["Shift"] : [] });
}

const studioPanel = (page: Page) => page.getByRole("region", { name: "Patch Studio" });

test("lists the mod's patches and opens one with its lines chosen and its result", async ({ page }) => {
  await boot(page);
  await openStudio(page);
  const panel = studioPanel(page);
  await expect(panel.getByRole("listitem")).toHaveCount(2);
  await panel.getByRole("button", { name: "Edit Log radio calls" }).click();
  await expect(panel.getByRole("heading", { name: "Edit patch" })).toBeVisible();
  await expect(panel.getByRole("textbox", { name: "Id" })).toHaveValue("field_radio:call");
  await expect(page.getByText("Lines 12")).toBeVisible();
  await expect(page.getByText("Found in 1 place")).toBeVisible();
  await page.getByRole("group", { name: "Show" }).getByRole("button", { name: "Result" }).click();
  await expect(page.getByText("Applies in 1 place")).toBeVisible();
  await expect(page.getByText("Compiles")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Result main.lua" })).toContainText('QM.log("radio call")');
});

test("a new pattern patch from chosen lines, with the ambiguous-anchor warning, saved into qm.toml", async ({ page }) => {
  await boot(page);
  await openStudio(page);
  await pickFile(page, "main.lua");
  // `setup()` is in two places: the count warns.
  await clickLine(page, 7);
  await expect(page.getByText("Found in 2 places")).toBeVisible();
  await expect(page.getByRole("button", { name: "line 2" })).toBeVisible();
  // Extending to the next line makes it unique.
  await page.getByRole("button", { name: "Extend down" }).click();
  await expect(page.getByText("Lines 7-8")).toBeVisible();
  await expect(page.getByText("Found in 1 place")).toBeVisible();

  await studioPanel(page).getByRole("button", { name: "New patch" }).click();
  await page.getByRole("menuitem", { name: /Pattern patch/ }).click();
  const panel = studioPanel(page);
  await expect(panel.getByRole("textbox", { name: "Lines to find" })).toHaveValue("setup()\ntick(dt)");
  await panel.getByRole("textbox", { name: "Name" }).fill("Slow ticks");
  await expect(panel.getByRole("textbox", { name: "Id" })).toHaveValue("field_radio:slow_ticks");
  const payload = panel.getByRole("textbox", { name: "Code to add" });
  await payload.click();
  await page.keyboard.type("    slowDown()");
  await expect(panel.getByLabel("Game lines above")).toContainText("tick(dt)");
  await page.getByRole("group", { name: "Show" }).getByRole("button", { name: "Result" }).click();
  await expect(page.getByText("Applies in 1 place")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Result main.lua" })).toContainText("slowDown()");

  await panel.getByRole("button", { name: "Add to qm.toml" }).click();
  await expect(panel.getByRole("heading", { name: "Edit patch" })).toBeVisible();
  // The file in the Files view shows it.
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Files" }).click();
  await expect(page.getByRole("textbox", { name: "Editing qm.toml" })).toContainText('id = "field_radio:slow_ticks"');
});

test("a patch whose lines are not in the file says so", async ({ page }) => {
  await boot(page);
  await openStudio(page);
  await pickFile(page, "main.lua");
  await studioPanel(page).getByRole("button", { name: "New patch" }).click();
  await page.getByRole("menuitem", { name: /Pattern patch/ }).click();
  const panel = studioPanel(page);
  await panel.getByRole("textbox", { name: "Name" }).fill("Nowhere");
  await panel.getByRole("textbox", { name: "Lines to find" }).fill("no such line");
  await page.getByRole("group", { name: "Show" }).getByRole("button", { name: "Result" }).click();
  await expect(page.getByText("Finds nothing in the file: the patch would not apply")).toBeVisible();
});

test("other mods' changes show on the file and leaving with an unsaved patch asks", async ({ page }) => {
  await boot(page);
  await openStudio(page);
  await pickFile(page, "includes/hud.lua");
  await expect(page.getByRole("textbox", { name: "Game file includes/hud.lua" })).not.toContainText("drawMinimap");
  await page.getByRole("switch", { name: "Other mods' changes" }).click();
  await expect(page.getByRole("textbox", { name: "Game file includes/hud.lua" })).toContainText("drawMinimap");
  await expect(page.locator(".qm-mark-mod")).toHaveCount(1);

  await studioPanel(page).getByRole("button", { name: "New patch" }).click();
  await page.getByRole("menuitem", { name: /Module patch/ }).click();
  await studioPanel(page).getByRole("textbox", { name: "Name" }).fill("Hud helpers");
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Saves", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Save your changes?" });
  await expect(dialog).toContainText("The patch Hud helpers");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Mod Engine" })).toBeVisible();
});

test("remove takes a patch out of qm.toml", async ({ page }) => {
  await boot(page);
  await openStudio(page);
  const panel = studioPanel(page);
  await panel.getByRole("button", { name: "Edit Longer radio range" }).click();
  await panel.getByRole("button", { name: "Remove" }).click();
  await page.getByRole("dialog", { name: "Remove this patch?" }).getByRole("button", { name: "Remove" }).click();
  await expect(panel.getByRole("heading", { name: /Patches of/ })).toBeVisible();
  await expect(panel.getByRole("listitem")).toHaveCount(1);
});

test("without the game's files the studio says where they come from", async ({ page }) => {
  await boot(page, { studioNoGame: true });
  await openStudio(page);
  await expect(page.getByText("No game files yet")).toBeVisible();
});

test("the studio fits both window sizes", async ({ page }) => {
  await boot(page);
  await openStudio(page);
  await studioPanel(page).getByRole("button", { name: "Edit Log radio calls" }).click();
  for (const size of [
    { width: 1280, height: 800 },
    { width: 2000, height: 1088 },
  ]) {
    await page.setViewportSize(size);
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    expect(height).toBe(size.height);
    const box = await page.getByRole("textbox", { name: "Game file main.lua" }).boundingBox();
    expect(box && box.width).toBeGreaterThan(330);
  }
});

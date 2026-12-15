import { expect, test } from "./fixtures";

test("switching a profile shows the preview and activates on confirm", async ({ page }) => {
  await page.goto("/");
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitemcheckbox", { name: /Vanilla Plus/ }).click();
  const dialog = page.getByRole("dialog", { name: "Switch profile" });
  await expect(dialog.getByText("Removed (4)")).toBeVisible();
  await expect(dialog.getByRole("alert")).toContainText("save slot");
  await dialog.getByRole("button", { name: "Switch profile" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId("profile-name")).toHaveText("Vanilla Plus");
});

test("the Vanilla entry switches to the built-in Vanilla profile and launches it", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitemcheckbox", { name: /The game without mods/ }).click();
  const dialog = page.getByRole("dialog", { name: "Switch profile" });
  await dialog.getByRole("button", { name: "Switch profile" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId("profile-name")).toHaveText("Vanilla");
  await expect(page.getByTestId("launch-button")).toHaveText("Launch");
  await page.getByTestId("launch-button").click();
  await expect.poll(() => page.evaluate(() => window.__qmMockLog?.launches)).toEqual([{ profile_id: "vanilla", method: null }]);
  await expect(page.getByTestId("launch-button")).toHaveText("Running", { timeout: 5000 });
});

test("manage profiles renames and blocks deleting the active profile", async ({ page }) => {
  await page.goto("/");
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitem", { name: "Manage profiles" }).click();
  const dialog = page.getByRole("dialog", { name: "Manage profiles" });
  await expect(dialog).toBeVisible();
  await expect(page.getByRole("tooltip")).toHaveCount(0);
  await expect(dialog.getByRole("button", { name: "Close" })).not.toBeFocused();
  await expect(dialog.getByRole("button", { name: "Delete" })).toBeDisabled();
  await expect(dialog.getByText("Switch to another profile before deleting this one.")).toBeVisible();
  await dialog.getByLabel("Profile name").fill("Renamed");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByTestId("profile-name")).toHaveText("Renamed");
});

test("a select inside a dialog opens on top, under its trigger, and Escape closes only the list", async ({ page }) => {
  await page.goto("/");
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitem", { name: "Manage profiles" }).click();
  const dialog = page.getByRole("dialog", { name: "Manage profiles" });
  const trigger = dialog.getByRole("combobox", { name: "Start the game with" });
  await trigger.click();
  const list = page.getByRole("listbox");
  await expect(list).toBeVisible();
  const t = (await trigger.boundingBox())!;
  const l = (await list.boundingBox())!;
  expect(Math.abs(l.y - (t.y + t.height))).toBeLessThan(16);
  expect(Math.abs(l.x - t.x)).toBeLessThan(16);
  // Nothing (the dialog included) covers the list.
  const onTop = await page.evaluate(({ x, y }) => !!document.elementFromPoint(x, y)?.closest('[role="listbox"]'), { x: l.x + l.width / 2, y: l.y + l.height / 2 });
  expect(onTop).toBe(true);
  await page.keyboard.press("Escape");
  await expect(list).toHaveCount(0);
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

test("qmpack_drop_opens_modpack_preview and imports a profile", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.waitForFunction(() => typeof window.__qmMockDrop === "function");
  await page.evaluate(() => window.__qmMockDrop!(["C:\\Packs\\night.qmpack"]));
  const dialog = page.getByRole("dialog", { name: "Import modpack" });
  await expect(dialog.getByRole("list", { name: "Mods in this modpack" }).getByText("Night Ops")).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Add mod" })).toHaveCount(0);
  await dialog.getByRole("button", { name: "Import" }).click();
  await expect(page.getByText('Imported the modpack "Night Ops".')).toBeVisible();
  await page.getByTestId("profile-picker").click();
  await expect(page.getByRole("menuitemcheckbox", { name: /Night Ops/ })).toBeVisible();
});

test("export as modpack from Manage profiles", async ({ page }) => {
  await page.goto("/");
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitem", { name: "Manage profiles" }).click();
  const manage = page.getByRole("dialog", { name: "Manage profiles" });
  await manage.getByRole("button", { name: "Export as modpack..." }).click();
  await expect(page.getByText("Saved the modpack as Default.qmpack.")).toBeVisible();
  // For a release: every mod's files, also those Browse can download.
  await manage.getByRole("checkbox", { name: "Put every mod's files in the modpack" }).check();
  await manage.getByRole("button", { name: "Export as modpack..." }).click();
  const exports = await page.evaluate(() => (window as unknown as { __qmMockLog: { modpackExports: unknown[] } }).__qmMockLog.modpackExports);
  expect(exports).toEqual([
    { profile: "default", allFiles: false },
    { profile: "default", allFiles: true },
  ]);
});

test("launching a profile whose save slot was played with mods it does not load warns first", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitemcheckbox", { name: /Vanilla Plus/ }).click();
  await page.getByRole("dialog", { name: "Switch profile" }).getByRole("button", { name: "Switch profile" }).click();
  await expect(page.getByTestId("profile-name")).toHaveText("Vanilla Plus");
  await page.getByTestId("launch-button").click();
  const dialog = page.getByRole("dialog", { name: "Before you launch" });
  const warning = dialog.getByLabel("Save slot warning");
  await expect(warning).toContainText("last played with");
  await expect(warning).toContainText("which this profile does not load");
  expect(await page.evaluate(() => window.__qmMockLog?.launches.length)).toBe(0);
  // The way out: the save slots page.
  await dialog.getByRole("button", { name: "Save slots" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: "Saves" })).toBeVisible();
  // Launch still goes ahead when chosen.
  await page.getByTestId("launch-button").click();
  await page.getByRole("dialog", { name: "Before you launch" }).getByRole("button", { name: "Launch" }).click();
  await expect.poll(() => page.evaluate(() => window.__qmMockLog?.launches.length)).toBe(1);
});

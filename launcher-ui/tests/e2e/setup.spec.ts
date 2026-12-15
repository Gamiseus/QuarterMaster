import { expect, test } from "./fixtures";

test("earlier data in AppData is offered before the first-run setup and moving it restarts", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { firstRun: true, legacyData: true }));
  await page.goto("/");
  const dialog = page.getByRole("dialog", { name: "Bring your earlier setup along?" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("AppData");
  // The first-run setup waits for the answer.
  await expect(page.getByRole("dialog", { name: "Welcome to QuarterMaster" })).toHaveCount(0);
  await dialog.getByRole("button", { name: "Move it here" }).click();
  await expect(dialog).toBeHidden();
  const log = await page.evaluate(() => window.__qmMockLog!);
  expect([log.legacyMoves, log.restarts]).toEqual([1, 1]);
});

test("starting fresh leaves the earlier data and opens the first-run setup", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { firstRun: true, legacyData: true }));
  await page.goto("/");
  await page.getByRole("dialog", { name: "Bring your earlier setup along?" }).getByRole("button", { name: "Start fresh" }).click();
  await expect(page.getByRole("dialog", { name: "Welcome to QuarterMaster" })).toBeVisible();
  expect(await page.evaluate(() => window.__qmMockLog!.legacyMoves)).toBe(0);
});

test("a manual install is listed with what Import does, then imported", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { manualInstall: true }));
  await page.goto("/");
  const dialog = page.getByRole("dialog", { name: "Import your manual install?" });
  await expect(dialog).toBeVisible();
  const list = dialog.getByRole("list", { name: "Mods found in the game folder" });
  await expect(list.getByRole("listitem")).toHaveCount(3);
  await expect(list).toContainText("Imported as 0.0.0");
  await expect(list).toContainText("Already installed (1.2.0)");
  await expect(dialog).toContainText("Deletes the old winmm.dll");
  await expect(dialog).toContainText("Nothing in it is deleted");
  await dialog.getByRole("button", { name: "Import" }).click();

  const done = page.getByRole("dialog", { name: "Manual install imported" });
  await expect(done.getByTestId("manual-result")).toContainText("2 mods are now in the library");
  await expect(done).toContainText("Old Sounds states no version");
  await expect(done).toContainText("GCore 1.2.0 is already in the library.");
  await done.getByRole("button", { name: "Done" }).click();
  await expect(done).toBeHidden();
  expect(await page.evaluate(() => window.__qmMockLog!.manualImports)).toBe(1);
});

test("Not now closes the manual install offer without importing", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { manualInstall: true }));
  await page.goto("/");
  const dialog = page.getByRole("dialog", { name: "Import your manual install?" });
  await dialog.getByRole("button", { name: "Not now" }).click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.__qmMockLog!.manualImports)).toBe(0);
});

test("Report a problem needs a title and text, then shows how to finish on GitHub", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Diagnostics" }).click();
  await page.getByRole("button", { name: "Report a problem..." }).click();
  const dialog = page.getByRole("dialog", { name: "Report a problem" });
  const open = dialog.getByRole("button", { name: "Open the issue page" });
  await expect(open).toBeDisabled();
  await dialog.getByRole("combobox", { name: "What is it about?" }).click();
  await page.getByRole("option", { name: "The game with mods" }).click();
  await dialog.getByLabel("Title").fill("Crash when opening the map");
  await dialog.getByLabel("What happened?").fill("The game closes when I press M.");
  await expect(dialog.getByRole("checkbox", { name: "Make a report file to attach" })).toBeChecked();
  await open.click();

  const done = page.getByRole("dialog", { name: "Finish the report on GitHub" });
  await expect(done.getByTestId("report-steps")).toContainText("QuarterMaster-report-20261115-101500.zip");
  const log = await page.evaluate(() => window.__qmMockLog!);
  expect(log.issueReports).toEqual([
    { area: "loader", title: "Crash when opening the map", description: "The game closes when I press M.", attach_files: true },
  ]);
  expect(log.reveals).toContain("diagnostics");
  await done.getByRole("button", { name: "Done" }).click();
  await expect(done).toBeHidden();
});

test("a new theme applies at once and the switch colour follows the colour vision mode", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Settings" }).click();
  const canvas = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  await page.getByRole("combobox", { name: "Theme" }).click();
  await page.getByRole("option", { name: "Black" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "black");
  const black = await canvas();
  await page.getByRole("combobox", { name: "Theme" }).click();
  await page.getByRole("option", { name: "Paper" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "paper");
  expect(await canvas()).not.toBe(black);

  const enabled = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--qm-enabled").trim());
  const before = await enabled();
  await page.getByRole("combobox", { name: "Colour vision" }).click();
  await page.getByRole("option", { name: "Deuteranopia" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-cvd", "deutan");
  expect(await enabled()).not.toBe(before);
});

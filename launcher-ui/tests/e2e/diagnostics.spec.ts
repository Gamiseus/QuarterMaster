import { expect, test, type Page } from "./fixtures";

async function openDiagnostics(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("button", { name: "Diagnostics" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Diagnostics" })).toBeVisible();
}

test("the health card shows how the active profile's last run ended", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { lastRun: "native_crash" }));
  await openDiagnostics(page);
  const checks = page.getByRole("list", { name: "Health checks" });
  await expect(checks.getByText("The game crashed (exit code 0xC0000005).")).toBeVisible();
});

test("Find the cause runs one test without the crash's suspect", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { lastRun: "lua_error", trialMs: 400 }));
  await openDiagnostics(page);
  const checks = page.getByRole("list", { name: "Health checks" });
  await checks.getByRole("button", { name: "Find the cause" }).click();
  const dialog = page.getByRole("dialog", { name: "Find the cause" });
  await expect(dialog.getByText("The crash report names the patch \"Targeting\" of AI Tweaks.")).toBeVisible();
  await expect(dialog.getByText("Your save is backed up before each test; a test without a mod can save a game without that mod's data.")).toBeVisible();
  await dialog.getByRole("button", { name: 'Test without the patch "Targeting" of AI Tweaks' }).click();
  await expect(dialog.getByText('The patch "Targeting" of AI Tweaks causes the crash: the game ran without problems without it.')).toBeVisible();
  const trials = await page.evaluate(() => window.__qmMockLog!.trials);
  expect(trials).toEqual([
    { changes: { pause_fixes: [], disable_patches: ["ai-targeting"], disable_mods: [] }, label: 'the patch "Targeting" of AI Tweaks' },
  ]);
  // The test run is the last run now; the profile itself was not changed.
  await expect(checks.getByText('Test without the patch "Targeting" of AI Tweaks. The game closed normally.')).toBeVisible();
  expect(await page.evaluate(() => window.__qmMockLog!.fixes)).toEqual([]);

  await dialog.getByRole("button", { name: "Restore the save from before the test" }).click();
  await dialog.getByRole("button", { name: "Restore save" }).click();
  await expect(page.getByText("The save is back to how it was before the test.")).toBeVisible();
  await dialog.getByRole("button", { name: "Turn off the patch" }).click();
  await expect(page.getByText('Kept the patch "Targeting" of AI Tweaks off in Default.')).toBeVisible();
  await expect(checks.getByText("Test plan")).toHaveCount(0);
});

test("the health card says a test plan is staged while the test runs", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { lastRun: "lua_error", trialMs: 60_000 }));
  await openDiagnostics(page);
  const checks = page.getByRole("list", { name: "Health checks" });
  await checks.getByRole("button", { name: "Find the cause" }).click();
  const dialog = page.getByRole("dialog", { name: "Find the cause" });
  await dialog.getByRole("button", { name: 'Test without the patch "Targeting" of AI Tweaks' }).click();
  await expect(
    checks.getByText('The plan of the test without the patch "Targeting" of AI Tweaks is staged. Your own plan is staged again when the game closes.'),
  ).toBeVisible();
});

test("Search recent changes finds a seeded cause in two tests", async ({ page }) => {
  await page.addInitScript(
    () => (window.__qmMockInit = { lastRun: "lua_error", driftedFix: true, bisectCulprit: "fx_0a11c0ffee02", trialMs: 300 }),
  );
  await openDiagnostics(page);
  await page.getByRole("list", { name: "Health checks" }).getByRole("button", { name: "Find the cause" }).click();
  const dialog = page.getByRole("dialog", { name: "Find the cause" });
  // The crash's suspect is not the cause.
  await dialog.getByRole("button", { name: 'Test without the patch "Targeting" of AI Tweaks' }).click();
  await expect(dialog.getByText('The problem came back without the patch "Targeting" of AI Tweaks, so it is not the cause.')).toBeVisible();

  await dialog.getByRole("button", { name: "Search recent changes" }).click();
  await expect(dialog.getByRole("list", { name: "Search steps" })).toBeVisible();
  const left = dialog.getByRole("list", { name: "3 suspects left:" });
  await expect(left.getByRole("listitem")).toHaveText([
    'the fix "Run Targeting before Target picker"',
    'the fix "Turn off Hotkeys"',
    'the patch "Target picker" of GCore',
  ]);
  await expect(dialog.getByText('Test 1 of about 2 leaves out the fix "Run Targeting before Target picker" and the fix "Turn off Hotkeys".')).toBeVisible();
  await dialog.getByRole("button", { name: "Launch test 1 of about 2" }).click();
  await expect(dialog.getByText('Test 2 of about 2 leaves out the fix "Run Targeting before Target picker".')).toBeVisible();
  await dialog.getByRole("button", { name: "Launch test 2 of about 2" }).click();

  await expect(dialog.getByText('The fix "Run Targeting before Target picker" causes the crash: the game ran without problems without it.')).toBeVisible();
  const trials = await page.evaluate(() => window.__qmMockLog!.trials);
  expect(trials.map((t) => [t.step ?? 1, t.changes.pause_fixes])).toEqual([
    [1, []],
    [1, ["fx_0a11c0ffee02", "fx_5e1d0c0ffee1"]],
    [2, ["fx_0a11c0ffee02"]],
  ]);
  expect(trials[1].bisect_id).toBeTruthy();
  expect(trials[2].bisect_id).toBe(trials[1].bisect_id);
  // Nothing in the profile changed until the fix button, which shows its preview first.
  expect(await page.evaluate(() => window.__qmMockLog!.fixes)).toEqual([]);
  await expect(dialog.getByRole("button", { name: "Restore the save from before the tests" })).toBeVisible();
  await dialog.getByRole("button", { name: "Pause the fix" }).click();
  await expect(page.getByText('Kept the fix "Run Targeting before Target picker" off in Default.')).toBeVisible();
  expect(await page.evaluate(() => window.__qmMockLog!.fixes)).toEqual(["pause:fx_0a11c0ffee02"]);
});

test("log_fills_remaining_height", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openDiagnostics(page);
  // The Live log panel reaches the screen's bottom padding; its text area fills the panel.
  const panel = await page.locator(".console").boundingBox();
  expect(800 - (panel!.y + panel!.height)).toBeLessThanOrEqual(24);
  const view = await page.getByRole("log", { name: "Log lines" }).boundingBox();
  expect(panel!.y + panel!.height - (view!.y + view!.height)).toBeLessThanOrEqual(24);
  expect(view!.height).toBeGreaterThan(200);
});

test("the health and crash cards scroll inside a capped height", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { health: "attention" }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await openDiagnostics(page);
  await expect(page.getByRole("list", { name: "Overwrite files" })).toBeVisible();
  const card = await page.locator(".health").boundingBox();
  expect(card!.height).toBeLessThanOrEqual(800 * 0.5 + 1);
  const region = page.getByRole("region", { name: "Health details" });
  expect(await region.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
});

test("in a short window the health card shows its checks at full width and the log still has room", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 });
  await openDiagnostics(page);
  const region = page.getByRole("region", { name: "Health details" });
  const box = (await region.boundingBox())!;
  const rows = page.locator(".health .rows > *");
  let shown = 0;
  for (const r of await rows.all()) {
    const b = await r.boundingBox();
    if (b && b.y >= box.y - 1 && b.y + b.height <= box.y + box.height + 1) shown++;
  }
  expect(shown).toBeGreaterThanOrEqual(2);
  const view = (await page.getByRole("log", { name: "Log lines" }).boundingBox())!;
  expect(view.height).toBeGreaterThan(100);
});

test("clearing the overwrite folder and marking the update as checked", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { health: "attention" }));
  await openDiagnostics(page);
  await page.getByRole("button", { name: "Clear overwrite folder" }).click();
  const dialog = page.getByRole("dialog", { name: "Clear the overwrite folder?" });
  await expect(dialog.getByText("and 2 more")).toBeVisible();
  await dialog.getByRole("button", { name: "Clear" }).click();
  await expect(page.getByText("Removed 12 overwrite files.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Clear overwrite folder" })).toHaveCount(0);

  await page.getByRole("button", { name: "Mark as checked" }).click();
  await expect(page.getByText("No change since the last launch.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Mark as checked" })).toHaveCount(0);
});

test("the log filter and pause", async ({ page }) => {
  await openDiagnostics(page);
  const log = page.getByRole("log", { name: "Log lines" });
  await page.getByRole("textbox", { name: "Filter log lines" }).fill("mission");
  await expect(log.locator("mark")).toHaveText(["Mission"]);
  await expect(log.getByText("Reinforcements arrived")).toHaveCount(0);
  await page.getByRole("textbox", { name: "Filter log lines" }).fill("");

  await page.getByRole("button", { name: "Pause" }).click();
  await page.evaluate(() => window.__qmMockEmit!({ type: "log_line", source: "runtime", line: "[game] paused line" }));
  await page.getByRole("button", { name: "1 new line" }).click();
  await expect(page.getByRole("button", { name: "Pause" })).toHaveAttribute("aria-pressed", "false");
  await expect(log.getByText("[game] paused line")).toBeVisible();
});

test("a diagnostic test run traces the suggested names and shows who set them", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { traceSuggestions: true, trialMs: 300 }));
  await openDiagnostics(page);
  await page.getByRole("button", { name: "Trace globals..." }).click();
  const dialog = page.getByRole("dialog", { name: "Trace globals in a test run" });
  await expect(dialog.getByLabel("Globals to watch")).toHaveValue("loadModSettings, saveModSettings");
  await expect(dialog.getByLabel("Functions whose callers to count")).toHaveValue("onDeath");
  await expect(dialog.getByTestId("trace-result")).toHaveCount(0);

  // A name that is not a name is refused; nothing starts.
  await dialog.getByLabel("Globals to watch").fill("not a.name");
  await dialog.getByRole("button", { name: "Start test run" }).click();
  await expect(page.getByText("'a.name' is not a global name. Use letters, digits and _ only.")).toBeVisible();
  await dialog.getByLabel("Globals to watch").fill("loadModSettings, saveModSettings");

  await dialog.getByRole("button", { name: "Start test run" }).click();
  const result = dialog.getByTestId("trace-result");
  await expect(result).toContainText("The game is running. Close it to see the full result.");
  await expect(result).toContainText("The game has closed. This is what it reported.", { timeout: 5000 });
  const first = result.getByTestId("trace-global").first();
  await expect(first).toContainText("loadModSettings Set 2 times, by 2 mods.");
  await expect(first).toContainText("main.lua line 210.");
  await expect(first).toContainText("More than one mod sets this name.");
  await expect(result.getByTestId("trace-global").nth(1)).toContainText("saveModSettings Set once, by the game's own code only.");
  await expect(result.getByTestId("trace-hook")).toContainText("onDeath Called 3 times from 2 places.");
  await expect(result.getByTestId("trace-hook")).toContainText("includes/urb_engine.lua line 42756: 1 call, in the game's own code.");
});

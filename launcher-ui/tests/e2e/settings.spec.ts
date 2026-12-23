import { expect, test, type Page } from "./fixtures";

async function openSettings(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
}

test("turning_off_auto_check_stops_scheduled_checks", async ({ page }) => {
  await page.clock.install();
  await openSettings(page);
  const checks = () => page.evaluate(() => window.__qmMockLog!.updateChecks);
  expect(await checks()).toBe(0);

  await page.clock.fastForward(6 * 60 * 60 * 1000);
  await expect.poll(checks).toBe(1);

  await page.getByRole("switch", { name: "Check for updates automatically" }).click();
  await expect(page.getByRole("switch", { name: "Check for updates automatically" })).not.toBeChecked();
  await page.clock.fastForward(12 * 60 * 60 * 1000);
  expect(await checks()).toBe(1);
});

test("the workspace can be synced and cleared but not auto-detected", async ({ page }) => {
  await openSettings(page);
  const ws = page.getByRole("group", { name: "Workspace mods folder" });
  await expect(ws.getByRole("button", { name: "Auto-detect" })).toHaveCount(0);
  await ws.getByRole("button", { name: "Sync now" }).click();
  await expect(page.getByText("Synced 2 workspace mods.")).toBeVisible();
  await ws.getByRole("button", { name: "Clear" }).click();
  await expect(ws.getByText("Not set")).toBeVisible();
  await expect(ws.getByRole("button", { name: "Sync now" })).toBeDisabled();
});

test("first run walks through the steps", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { firstRun: true }));
  await page.goto("/");
  const dialog = page.getByRole("dialog", { name: "Welcome to QuarterMaster" });
  await expect(dialog).toBeVisible();
  // The language comes first, and stands on Windows' own when there is a pack, else on English.
  await expect(dialog.getByText("Step 1 of 4")).toBeVisible();
  await expect(dialog.getByRole("radio", { name: "English" })).toBeChecked();
  await expect(dialog.getByRole("radio", { name: /简体中文/ })).toBeVisible();
  await dialog.getByRole("button", { name: "Next" }).click();
  await expect(dialog.getByText("The game and your saves")).toBeVisible();
  // A click beside the dialog or Escape must not end the setup.
  await page.mouse.click(20, 400);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeVisible();
  expect(await page.evaluate(() => window.__qmMockLog!.settingsPatches)).toEqual([{ onboarding: false, language: "en" }]);
  await expect(dialog.getByText("C:\\Games\\Mud and Blood\\mnb.exe")).toBeVisible();
  await dialog.getByRole("button", { name: "Next" }).click();
  // The workspace step explains the folder and suggests one beside the program.
  await expect(dialog.getByText("Workspace folder", { exact: true })).toBeVisible();
  await expect(dialog.getByRole("group", { name: "Workspace mods folder" })).toContainText("mod-workspace");
  await dialog.getByRole("button", { name: "Next" }).click();
  await expect(dialog.getByText("Launch method", { exact: true })).toBeVisible();
  // Next turns into Finish in place, so focus does not jump to Close (whose tooltip would pop up).
  await expect(dialog.getByRole("button", { name: "Finish" })).toBeFocused();
  await dialog.getByRole("radio", { name: /Direct/ }).click();
  await dialog.getByRole("button", { name: "Finish" }).click();
  await expect(dialog).toBeHidden();

  const log = await page.evaluate(() => window.__qmMockLog!.settingsPatches);
  expect(log.at(-1)).toMatchObject({ default_launch_method: "direct_exe", onboarding: true });
  expect(String(log.at(-1)?.workspace_mods_dir)).toContain("mod-workspace");
  // The settings invalidation reloads settings; the dialog must stay closed.
  await page.evaluate(() => window.__qmMockEmit!({ type: "invalidated", scope: "settings" }));
  await page.waitForTimeout(300);
  await expect(dialog).toBeHidden();
});

test("first run downloads the language and goes on in it", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { firstRun: true, windowsChinese: true }));
  await page.goto("/");
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("radio", { name: /简体中文/ })).toBeChecked();
  await expect(dialog.getByText("Download, 1.6 MB")).toBeVisible();
  await dialog.getByRole("button", { name: "Next" }).click();
  await expect(dialog.getByRole("status")).toHaveText("Downloading 简体中文...");
  await expect(dialog.getByText("游戏和存档")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "zh-Hans");
  // Back to the language: English again, without a download.
  await dialog.getByRole("button", { name: "返回" }).click();
  await dialog.getByRole("radio", { name: "English" }).click();
  await dialog.getByRole("button", { name: "下一步" }).click();
  await expect(dialog.getByText("The game and your saves")).toBeVisible();
});

test("first run offline says so and goes on in English", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { firstRun: true, windowsChinese: true, offline: true }));
  await page.goto("/");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Next" }).click();
  await expect(page.getByText("The language could not be downloaded. Check your internet connection and try again.")).toBeVisible();
  await expect(dialog.getByRole("radio", { name: /简体中文/ })).toBeChecked();
  await dialog.getByRole("radio", { name: "English" }).click();
  await dialog.getByRole("button", { name: "Next" }).click();
  await expect(dialog.getByText("The game and your saves")).toBeVisible();
});

test("a language is offered to those who were never asked", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { windowsChinese: true }));
  await page.goto("/");
  // The buttons leave the message its width: it reads in one or two lines.
  const message = page.getByText("QuarterMaster and the game can be in 简体中文.");
  expect((await message.boundingBox())!.height).toBeLessThan(50);
  await page.getByRole("button", { name: "Download 简体中文 (1.6 MB)" }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "zh-Hans");
});

test("appearance_persists_and_applies_before_mount", async ({ page }) => {
  await openSettings(page);
  await page.getByRole("combobox", { name: /^Theme/ }).click();
  await page.getByRole("option", { name: "Light" }).click();
  // Colour vision is one row: the modes are in its select, and the samples follow the pick.
  await page.getByRole("combobox", { name: /^Colour vision/ }).click();
  await expect(page.getByRole("option")).toHaveCount(5);
  await page.getByRole("option", { name: "Deuteranopia" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-cvd", "deutan");
  await expect(page.locator("[data-cvd-preview]")).toHaveAttribute("data-cvd-preview", "deutan");
  await page.getByRole("combobox", { name: /^Colour vision/ }).click();
  await page.getByRole("option", { name: "Standard" }).click();
  const slider = page.getByRole("slider", { name: "Text size" });
  await slider.fill("1.5");
  await slider.dispatchEvent("change");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");

  // Record what the document looks like when the app first puts anything in #app.
  await page.addInitScript(() => {
    const seen = (window as unknown as { __boot?: unknown[] });
    new MutationObserver((_, obs) => {
      const app = document.getElementById("app");
      if (app && app.childElementCount > 0) {
        seen.__boot = [document.documentElement.dataset.theme, document.documentElement.style.getPropertyValue("--qm-text-14")];
        obs.disconnect();
      }
    }).observe(document, { childList: true, subtree: true });
  });
  await page.reload();
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  const boot = await page.evaluate(() => (window as unknown as { __boot?: unknown[] }).__boot);
  expect(boot).toEqual(["light", "21px"]);
});

const box = (page: Page, heading: string) =>
  page
    .locator(".settings-card", { has: page.getByRole("heading", { name: heading, exact: true }) })
    .evaluate((el) => el.getBoundingClientRect().toJSON() as { top: number; bottom: number; left: number; right: number });

for (const size of [
  { width: 2000, height: 1088, rows: [["Paths", "Launch"], ["Updates", "Backups", "Folders"], ["Appearance", "About"]], full: "Game window" },
  { width: 1280, height: 800, rows: [["Updates", "Folders"]], full: "Paths" },
]) {
  test(`at ${size.width}px the cards of a row share their top and bottom edges and fill the width`, async ({ page }) => {
    await page.setViewportSize({ width: size.width, height: size.height });
    await openSettings(page);
    const full = await box(page, size.full);
    for (const row of size.rows) {
      const boxes = await Promise.all(row.map((h) => box(page, h)));
      for (const b of boxes) {
        expect(Math.abs(b.top - boxes[0].top), `${row.join(", ")}: top`).toBeLessThanOrEqual(1);
        expect(Math.abs(b.bottom - boxes[0].bottom), `${row.join(", ")}: bottom`).toBeLessThanOrEqual(1);
      }
      // No empty side: a row starts and ends where a full-width card does.
      expect(Math.abs(boxes[0].left - full.left)).toBeLessThanOrEqual(1);
      expect(Math.abs(boxes[boxes.length - 1].right - full.right)).toBeLessThanOrEqual(1);
    }
    // The three groups are labelled.
    for (const name of ["Game", "Mods and saves", "QuarterMaster"]) {
      await expect(page.getByRole("heading", { level: 2, name, exact: true })).toBeVisible();
    }
    // A row keeps its control on the label's line, not under the text.
    const row = page.getByRole("group", { name: "Start the game with" });
    const label = (await row.getByText("Start the game with", { exact: true }).first().boundingBox())!;
    const control = (await row.getByRole("combobox").boundingBox())!;
    expect(control.x).toBeGreaterThan(label.x + label.width);
    expect(control.y).toBeLessThan(label.y + label.height + 30);
  });
}


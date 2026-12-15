import { expect, test, type Page } from "./fixtures";

type Log = NonNullable<Window["__qmMockLog"]>;
// The mock backend installs after an async import, so wait for it before reading the log.
const mockLog = async (page: Page): Promise<Log> => {
  await page.waitForFunction(() => window.__qmMockLog !== undefined);
  return page.evaluate(() => structuredClone(window.__qmMockLog!));
};

async function rowNames(page: Page): Promise<string[]> {
  return page.getByRole("grid", { name: "Mods" }).getByRole("row").evaluateAll((rows) =>
    rows.map((r) => r.getAttribute("aria-label") ?? ""),
  );
}

/** Row labels from the DOM, including the placeholder row (hidden from the role query) during a drag. */
async function domRowNames(page: Page): Promise<string[]> {
  return page.locator('[role="grid"] [role="row"]').evaluateAll((rows) => rows.map((r) => r.getAttribute("aria-label") ?? ""));
}

test("mod list shows separators, rows and status", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  expect(await rowNames(page)).toEqual([
    "Separator Framework",
    "GCore",
    "GMenu",
    "Better Medics",
    "Separator Gameplay",
    "Tactical HUD",
    "Vehicle Pack",
    "AI Tweaks",
  ]);
  await expect(page.getByRole("row", { name: "GMenu" }).getByText("Update")).toBeVisible();
  await expect(page.getByRole("row", { name: "Tactical HUD" }).getByText("1 conflict")).toBeVisible();
  // Broken patches show on rows whose mod was never opened in the detail panel.
  await expect(page.getByRole("row", { name: "GMenu" }).getByText("1 broken")).toBeVisible();
  await expect(page.getByRole("row", { name: "AI Tweaks" }).getByText("1 broken")).toBeVisible();
  await expect(page.getByRole("row", { name: "Better Medics" }).getByText("1 patch")).toBeVisible();
});

test("dragging a row by its handle reorders the list", async ({ page }) => {
  await page.goto("/");
  const source = page.getByRole("row", { name: "AI Tweaks" }).locator(".handle");
  const target = page.getByRole("row", { name: "Tactical HUD" });
  await expect(target).toBeVisible();
  const from = (await source.boundingBox())!;
  const to = (await target.boundingBox())!;
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  for (let i = 1; i <= 10; i++) {
    await page.mouse.move(from.x + from.width / 2, from.y + ((to.y + 4 - from.y) * i) / 10);
  }
  // svelte-dnd-action tracks the pointer on a timer, so releasing right after the last move can
  // drop at the previous slot. Release only once the placeholder row sits in the target slot.
  const expected = ["Separator Gameplay", "AI Tweaks", "Tactical HUD", "Vehicle Pack"];
  await expect(page.locator(".item.shadow")).toHaveCount(1);
  await expect.poll(async () => (await domRowNames(page)).slice(4, 8)).toEqual(expected);
  await page.mouse.up();
  await expect(page.locator(".item.shadow")).toHaveCount(0);
  await expect.poll(async () => (await rowNames(page)).slice(4, 8)).toEqual(expected);
});

test("refused writes while the game runs revert and show the banner", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GMenu" })).toBeVisible();
  await page.getByTestId("launch-button").click();
  await expect(page.getByTestId("launch-button")).toHaveText("Running", { timeout: 5000 });
  const box = page.getByRole("row", { name: "GMenu" }).getByRole("checkbox");
  await expect(box).toBeChecked();
  await box.click();
  await expect(page.getByText("The game is running. Close it to change mods.")).toBeVisible();
  await expect(box).toBeChecked();
});

test("detail panel shows the focused mod's readme, options and patches", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("row", { name: "AI Tweaks" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await expect(detail.getByRole("heading", { name: "AI Tweaks", level: 2 })).toBeVisible();
  // The readme's picture from the mod's folder is shown, not linked.
  await expect(detail.getByRole("img", { name: "Screenshot" })).toBeVisible();
  await expect(detail.getByRole("link", { name: "Screenshot" })).toHaveCount(0);
  await detail.getByRole("tab", { name: "Patches" }).click();
  await expect(detail.getByText("Broken")).toBeVisible();
  await expect(detail.getByRole("button", { name: "Resolve..." }).first()).toBeVisible();
  await expect(detail.getByRole("button", { name: "Pick winner" })).toHaveCount(0);

  await page.getByRole("row", { name: "GMenu" }).click();
  await detail.getByRole("tab", { name: "Options" }).click();
  await expect(detail.getByRole("switch", { name: "Show hints" })).toBeVisible();
});

test("enabling a mod shows a new conflict and disabling it clears it", async ({ page }) => {
  await page.goto("/");
  const vehicle = page.getByRole("row", { name: "Vehicle Pack" });
  const health = page.getByTestId("health-summary");
  await expect(vehicle.getByText("1 patch")).toBeVisible();
  await expect(health).toHaveText("2 conflicts");

  const medics = page.getByRole("row", { name: "Better Medics" });
  await medics.getByRole("checkbox").click();
  await expect(vehicle.getByText("1 conflict")).toBeVisible();
  await expect(medics.getByText("1 conflict")).toBeVisible();
  await expect(health).toHaveText("3 conflicts");

  await medics.getByRole("checkbox").click();
  await expect(vehicle.getByText("1 patch")).toBeVisible();
  await expect(health).toHaveText("2 conflicts");
});

test("the banner's one-click fix re-enables a missing dependency", async ({ page }) => {
  await page.goto("/");
  const launch = page.getByTestId("launch-button");
  const gcore = page.getByRole("row", { name: "GCore" }).getByRole("checkbox");
  await gcore.click();
  await expect(gcore).not.toBeChecked();
  const banner = page.getByRole("alert").filter({ hasText: "requires GCore, which is not enabled." });
  await expect(banner).toBeVisible();

  await banner.getByRole("button", { name: "Enable GCore" }).click();
  await expect(gcore).toBeChecked();
  await expect(banner).toBeHidden();
  await expect(launch).toBeEnabled();
  await launch.click();
  await expect(page.getByRole("dialog", { name: "Fix before launching" })).toBeHidden();
  await expect.poll(async () => (await mockLog(page)).launches).toEqual([{ profile_id: "default", method: null }]);
});

test("an error diagnostic gates the launch behind the pre-launch dialog", async ({ page }) => {
  await page.goto("/");
  const launch = page.getByTestId("launch-button");
  await expect(launch).toBeEnabled();
  const gcore = page.getByRole("row", { name: "GCore" }).getByRole("checkbox");
  await gcore.click();
  // The load order refreshes asynchronously; launching before the error shows would skip the gate.
  await expect(gcore).not.toBeChecked();
  await expect(page.getByRole("alert").filter({ hasText: "GMenu requires GCore, which is not enabled." })).toBeVisible();
  await launch.click();
  const dialog = page.getByRole("dialog", { name: "Fix before launching" });
  await expect(dialog.getByText("GMenu requires GCore, which is not enabled.")).toBeVisible();
  await expect(page.getByRole("tooltip")).toHaveCount(0);
  await expect(dialog).toBeFocused();
  expect((await mockLog(page)).launches).toEqual([]);

  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(launch).toBeFocused();
  await launch.click();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toBeHidden();
  expect((await mockLog(page)).launches).toEqual([]);

  await launch.click();
  await dialog.getByRole("button", { name: "Launch anyway" }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(async () => (await mockLog(page)).launches).toEqual([{ profile_id: "default", method: null }]);
});

test("the dialog traps Tab and Shift+Tab inside and wraps", async ({ page }) => {
  await page.goto("/");
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitem", { name: "Manage profiles" }).click();
  const dialog = page.getByRole("dialog", { name: "Manage profiles" });
  await expect(dialog).toBeVisible();
  const label = () =>
    page.evaluate(() => {
      const el = document.activeElement;
      const inside = !!el?.closest("dialog[open]");
      return { inside, name: el?.getAttribute("aria-label") ?? el?.textContent?.trim() ?? "" };
    });
  const start = await label();
  expect(start.inside).toBe(true);
  // Far more presses than the dialog has controls: focus must wrap, never leave, and revisit Close and the start.
  const seen: string[] = [];
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press("Tab");
    const now = await label();
    expect(now.inside).toBe(true);
    seen.push(now.name);
  }
  expect(seen).toContain("Close");
  expect(seen.filter((n) => n === start.name).length).toBeGreaterThan(1);

  // Shift+Tab from the first control (Close) wraps to the last one, still inside the dialog.
  await dialog.getByRole("button", { name: "Close" }).focus();
  await page.keyboard.press("Shift+Tab");
  const back = await label();
  expect(back.inside).toBe(true);
  expect(back.name).not.toBe("Close");
  await page.keyboard.press("Tab");
  expect((await label()).name).toBe("Close");
});

import { expect, test, type Page } from "./fixtures";

test.describe("diff view", () => {
  test("a 10,000-line file scrolls to the end with a small DOM", async ({ page }) => {
    await page.goto("/?harness=diff");
    const view = page.getByRole("region", { name: "Changes in scripts/big.lua" });
    await expect(view).toBeVisible();
    await expect(page.getByRole("status")).toHaveText("20 changes");
    const rows = page.locator("[data-index]");
    expect(await rows.count()).toBeLessThan(300);

    await view.evaluate((el) => (el.scrollTop = el.scrollHeight));
    await expect(page.locator('[data-index="9999"]')).toContainText("local value_10000 = 10000");
    expect(await rows.count()).toBeLessThan(300);
  });

  test("N jumps between changes", async ({ page }) => {
    await page.goto("/?harness=diff");
    const view = page.getByRole("region", { name: "Changes in scripts/big.lua" });
    await view.focus();
    await page.keyboard.press("n");
    await expect(page.getByRole("status")).toHaveText("Change 1 of 20");
    await expect(page.locator('[data-index="499"]')).toContainText("-- tuned");
    await page.keyboard.press("n");
    await expect(page.getByRole("status")).toHaveText("Change 2 of 20");
    await expect(page.locator('[data-index="999"]')).toBeInViewport();
    await expect(page.locator('[data-index="999"]')).toContainText("AI Tweaks");
  });
});

/** The mock's pending update shows a toast that stays until dismissed; it covers the corner. */
async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await expect(ready).toHaveCount(0);
}

test.describe("patches tab", () => {
  test("disable a patch with its dependent and see the diff change", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
    await dismissReady(page);
    await page.getByRole("tab", { name: "Patches" }).click();

    const files = page.getByRole("list", { name: "Changed files" });
    await files.getByRole("button", { name: /scripts\/ui\/hud\.lua/ }).click();
    const diff = page.getByRole("region", { name: "Changes in scripts/ui/hud.lua" });
    await expect(diff).toContainText("drawMinimap()");
    await expect(diff).toContainText("drawCompass()");

    const strip = page.getByRole("list", { name: "Patches in application order" });
    await strip.getByRole("button", { name: /Minimap/ }).click();
    const inspector = page.getByRole("region", { name: "Patch details" });
    await expect(inspector.getByRole("list", { name: "Required by" })).toContainText("hud-compass");

    await inspector.getByRole("button", { name: "Disable for this profile" }).click();
    const dialog = page.getByRole("dialog", { name: 'Disable "Minimap"?' });
    await expect(dialog).toContainText('Disabling "Minimap" also stops 1 patch that needs it:');
    await expect(dialog.getByRole("listitem")).toHaveText(["Compass"]);
    await dialog.getByRole("button", { name: "Disable all 2" }).click();
    await expect(dialog).toBeHidden();

    // Both are disabled and the file no longer has their lines.
    await expect(strip.getByRole("button", { name: /Minimap/ })).toContainText("Disabled");
    await expect(strip.getByRole("button", { name: /Compass/ })).toContainText("Disabled");
    await expect(diff).not.toContainText("drawMinimap()");
    await expect(diff).not.toContainText("drawCompass()");
    await expect(inspector.getByRole("button", { name: "Enable" })).toBeVisible();
  });

  test("the detail panel links a patch into the patch view", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("row", { name: "AI Tweaks" }).click();
    const detail = page.getByRole("complementary", { name: "Mod details" });
    await detail.getByRole("tab", { name: "Patches" }).click();
    await detail.getByRole("button", { name: "Show Targeting in patch view" }).click();
    await expect(page.getByRole("tab", { name: "Patches", selected: true }).first()).toBeVisible();
    await expect(page.getByRole("button", { name: /scripts\/ai\.lua/ })).toHaveAttribute("aria-current", "true");
    await expect(page.getByRole("region", { name: "Patch details" })).toContainText("Targeting");
  });

  test("main.lua, 10,000 lines, opens trimmed and folded", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("tab", { name: "Patches" }).click();
    await page.getByRole("button", { name: /^main\.lua/ }).click();
    const diff = page.getByRole("region", { name: "Changes in main.lua" });
    await expect(diff).toContainText("gcore.init()");
    expect(await page.locator("[data-index]").count()).toBeLessThan(60);
    await expect(page.getByRole("button", { name: /unchanged lines/ }).last()).toContainText("9876 unchanged lines");
  });
});

test.describe("failure groups", () => {
  test("a patch that fails because another is off folds under it", async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { failureChain: true }));
    await page.goto("/");
    await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
    await dismissReady(page);
    await page.getByRole("row", { name: "Tactical HUD" }).click();
    const detail = page.getByRole("complementary", { name: "Mod details" });
    await detail.getByRole("tab", { name: "Patches" }).click();
    const group = detail.getByTestId("failure-group");
    await expect(group).toContainText("1 patch fails because Tactical HUD's Minimap is turned off.");
    const members = group.getByRole("list", { name: "Patches that fail with it" });
    await expect(members).toBeHidden();
    await group.getByText("Show the patch").click();
    await expect(members).toContainText("Compass");
    await expect(members).toContainText("resulted in 0 matches");
    await members.getByRole("button", { name: "Resolve..." }).click();
    await expect(page.getByRole("dialog", { name: "Resolve conflict" })).toBeVisible();
  });
});

test.describe("patch order view", () => {
  test("moving a patch earlier makes its broken anchor apply", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
    await dismissReady(page);
    await page.getByRole("tab", { name: "Patches" }).click();
    await page.getByRole("list", { name: "Changed files" }).getByRole("button", { name: /scripts\/ai\.lua/ }).click();
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Order" }).click();

    const list = page.getByRole("list", { name: "Patch order in scripts/ai.lua" });
    await expect(list.getByRole("listitem")).toHaveCount(2);
    await expect(list.getByRole("listitem").nth(0)).toContainText("Target picker");
    await expect(page.getByRole("status").filter({ hasText: "in this file" })).toHaveText("1 applied, 1 broken in this file.");

    await list.getByRole("listitem").nth(1).focus();
    await page.keyboard.press("Alt+ArrowUp");
    // Every move is previewed before it is saved.
    const dialog = page.getByRole("dialog", { name: "Move Targeting?" });
    await expect(dialog).toContainText("Targeting will run before Target picker in scripts/ai.lua.");
    await expect(dialog).toContainText("Changes 1 file: scripts/ai.lua.");
    expect(await page.evaluate(() => window.__qmMockLog?.orderRules)).toEqual([]);
    // AI Tweaks requires GCore: running its patch first warns and asks first.
    await expect(dialog).toContainText("AI Tweaks requires GCore; this runs AI Tweaks's patch before GCore's.");
    await expect(dialog.getByRole("button", { name: "Move it" })).toBeDisabled();
    await dialog.getByRole("checkbox", { name: "I understand" }).click();
    await dialog.getByRole("button", { name: "Move it" }).click();
    await expect(dialog).toBeHidden();
    await expect(list.getByRole("listitem").nth(0)).toContainText("Targeting");
    await expect(list.getByRole("listitem").nth(0)).toContainText("Moved by you");
    expect(await page.evaluate(() => window.__qmMockLog?.orderRules)).toEqual([{ patch: "ai-targeting", before: ["core-targets"], after: [] }]);

    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Changes" }).click();
    const strip = page.getByRole("list", { name: "Patches in application order" });
    await expect(strip.getByRole("button", { name: /Targeting/ })).toContainText("Applied");

    // Reset puts it back.
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Order" }).click();
    await list.getByRole("listitem").nth(0).getByRole("button", { name: "Reset" }).click();
    await expect(list.getByRole("listitem").nth(0)).toContainText("Target picker");
  });

  test("an anchor on another patch's code is a dashed edge", async ({ page }) => {
    await page.goto("/");
    await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
    await dismissReady(page);
    await page.getByRole("tab", { name: "Patches" }).click();
    await page.getByRole("list", { name: "Changed files" }).getByRole("button", { name: /scripts\/ui\/hud\.lua/ }).click();
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Order" }).click();
    const list = page.getByRole("list", { name: "Patch order in scripts/ui/hud.lua" });
    await expect(list.getByRole("listitem")).toHaveCount(3);
    const ends = list.getByRole("img", { name: "Inferred: Compass uses Minimap's line" });
    await expect(ends).toHaveCount(2);
    await ends.first().hover();
    await expect(page.getByRole("tooltip")).toContainText("Inferred: Compass uses Minimap's line");
  });

  test("the detail panel links to a file's patch order", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("row", { name: "AI Tweaks" }).click();
    const detail = page.getByRole("complementary", { name: "Mod details" });
    await detail.getByRole("tab", { name: "Load order" }).click();
    await detail.getByRole("button", { name: "scripts/ai.lua" }).click();
    await expect(page.getByRole("list", { name: "Patch order in scripts/ai.lua" })).toBeVisible();
  });
});

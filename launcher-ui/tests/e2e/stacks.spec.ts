import { expect, test, type Page } from "./fixtures";

/** The mock's pending update shows a toast that stays until dismissed; it covers the corner. */
async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await expect(ready).toHaveCount(0);
}

async function openPatches(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await dismissReady(page);
  await page.getByRole("tab", { name: "Patches" }).first().click();
}

async function openSharedLines(page: Page) {
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Order" }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Shared lines" }).click();
}

const STACK = "Line 121: initGame() (3 mods add code after it)";

test.describe("shared lines", () => {
  test("show the order the game runs and why", async ({ page }) => {
    await openPatches(page);
    await openSharedLines(page);
    const stack = page.getByRole("article", { name: STACK });
    await expect(stack).toContainText("in love.load");
    const rows = stack.getByRole("list", { name: "Code after line 121" }).getByRole("listitem");
    await expect(rows).toHaveCount(3);
    await expect(rows.nth(0)).toContainText("Core init");
    // GCore moved from last to first, so it gets no "Older order" badge.
    await expect(rows.nth(0)).not.toContainText("Older order");
    await expect(rows.nth(1)).toContainText("AI init");
    await expect(rows.nth(1)).toContainText("Below GCore: AI Tweaks loads after GCore");
    await expect(rows.nth(2)).toContainText("Vehicle init");
    await expect(stack).toContainText("Was: AI Tweaks, Vehicle Pack, GCore");

    // The inspector says why too.
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Changes" }).click();
    await page.getByRole("list", { name: "Changed files" }).getByRole("button", { name: /^main\.lua/ }).click();
    await page.getByRole("list", { name: "Patches in application order" }).getByRole("button", { name: /AI init/ }).click();
    await expect(page.getByRole("region", { name: "Patch details" }).getByRole("list", { name: "Shared lines" })).toHaveText(
      "AI Tweaks loads after GCore, so its code goes below GCore's at line 121.",
    );
  });

  test("switch to the older order through the preview", async ({ page }) => {
    await openPatches(page);
    await openSharedLines(page);
    const mode = page.getByRole("combobox", { name: /Code at shared lines/ });
    await expect(mode).toContainText("Dependencies first (recommended)");
    await mode.click();
    await page.getByRole("option", { name: "Older order" }).click();

    const dialog = page.getByRole("dialog", { name: "Use the older order?" });
    const change = dialog.getByRole("list", { name: "Shared lines that change" }).getByRole("listitem").first();
    await expect(change).toContainText(STACK);
    await expect(change.getByRole("list", { name: "Now" }).getByRole("listitem")).toHaveText(["GCore", "AI Tweaks", "Vehicle Pack"]);
    await expect(change.getByRole("list", { name: "After the change" }).getByRole("listitem")).toHaveText(["AI Tweaks", "Vehicle Pack", "GCore"]);
    expect(await page.evaluate(() => window.__qmMockLog?.stackingSets)).toEqual([]);
    await dialog.getByRole("button", { name: "Apply" }).click();
    await expect(dialog).toBeHidden();
    expect(await page.evaluate(() => window.__qmMockLog?.stackingSets)).toEqual(["legacy"]);

    await expect(mode).toContainText("Older order");
    const rows = page.getByRole("article", { name: STACK }).getByRole("listitem");
    await expect(rows.nth(0)).toContainText("AI init");
    await expect(rows.nth(2)).toContainText("Core init");
    await expect(page.getByRole("article", { name: STACK })).not.toContainText("Was:");
  });

  test("cancel keeps the mode in use", async ({ page }) => {
    await openPatches(page);
    const mode = page.getByRole("combobox", { name: /Code at shared lines/ });
    await mode.click();
    await page.getByRole("option", { name: "Load order" }).click();
    const dialog = page.getByRole("dialog", { name: "Use load order?" });
    await expect(dialog.getByRole("list", { name: "Shared lines that change" })).toBeVisible();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(dialog).toBeHidden();
    await expect(mode).toContainText("Dependencies first (recommended)");
    expect(await page.evaluate(() => window.__qmMockLog?.stackingSets)).toEqual([]);
  });
});

test.describe("moving a block at a shared line", () => {
  const names = (page: Page) => page.getByRole("article", { name: STACK }).locator("ol > li .name").allTextContents();
  const fixesMade = (page: Page) => page.evaluate(() => window.__qmMockLog?.fixes.filter((f) => f.startsWith("create:")));

  /** Applies the move in the open dialog and checks the new order and the one StackRule fix. */
  async function applyMove(page: Page, title: string) {
    const dialog = page.getByRole("dialog", { name: title });
    await expect(dialog).toContainText("Vehicle Pack's code goes above AI Tweaks's after line 121 of main.lua");
    await expect(dialog).toContainText("Changes the order at 1 shared line");
    const change = dialog.getByRole("list", { name: "Shared lines that change" }).getByRole("listitem").first();
    await expect(change.getByRole("list", { name: "After the change" }).getByRole("listitem")).toHaveText(["GCore", "Vehicle Pack", "AI Tweaks"]);
    // Previewed only: nothing is saved before Move it.
    expect(await fixesMade(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Move it" }).click();
    await expect(dialog).toBeHidden();
    const rows = page.getByRole("article", { name: STACK }).getByRole("listitem");
    await expect(rows.nth(1)).toContainText("Vehicle init");
    await expect(rows.nth(2)).toContainText("AI init");
    await expect(rows.nth(2)).toContainText("Moved by you");
    expect(await fixesMade(page)).toEqual(["create:stack_rule:vehicle-init"]);
  }

  test("dragging a block by its grip moves it through the preview", async ({ page }) => {
    await openPatches(page);
    await openSharedLines(page);
    const rows = page.getByRole("article", { name: STACK }).getByRole("listitem");
    await expect(rows).toHaveCount(3);
    const from = (await rows.nth(2).locator(".handle").boundingBox())!;
    const to = (await rows.nth(1).boundingBox())!;
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
    await page.mouse.down();
    for (let i = 1; i <= 10; i++) {
      await page.mouse.move(from.x + from.width / 2, from.y + ((to.y + 2 - from.y) * i) / 10);
    }
    // svelte-dnd-action tracks the pointer on a timer: release once the placeholder is in place.
    await expect.poll(() => names(page)).toEqual(["Core init", "Vehicle init", "AI init"]);
    await page.mouse.up();
    await applyMove(page, "Move Vehicle Pack's block?");
  });

  test("a block above a mod it depends on asks I understand first", async ({ page }) => {
    await openPatches(page);
    await openSharedLines(page);
    await page.getByRole("article", { name: STACK }).getByRole("listitem").nth(0).focus();
    await page.keyboard.press("Alt+ArrowDown");
    const dialog = page.getByRole("dialog", { name: "Move GCore's block?" });
    await expect(dialog).toContainText("AI Tweaks requires GCore; putting AI Tweaks's block above GCore's may break it.");
    const go = dialog.getByRole("button", { name: "Move it" });
    await expect(go).toBeDisabled();
    await dialog.getByRole("checkbox", { name: "I understand" }).click();
    await go.click();
    await expect(dialog).toBeHidden();
    await expect.poll(() => names(page)).toEqual(["AI init", "Core init", "Vehicle init"]);
    expect(await fixesMade(page)).toEqual(["create:stack_rule:core-init"]);
  });
});

test.describe("stacking notice", () => {
  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { stackingUnseen: true }));
  });

  test("an older profile is asked in the Patches tab", async ({ page }) => {
    await openPatches(page);
    const notice = page.locator(".stacking-notice");
    await expect(notice).toContainText("This changes 1 place in this profile.");
    await expect(page.getByRole("combobox", { name: /Code at shared lines/ })).toContainText("Older order");
    await notice.getByRole("button", { name: "Review" }).click();
    await expect(notice.getByRole("list", { name: "Shared lines that change" })).toContainText(STACK);
    await notice.getByRole("button", { name: "Use dependency order" }).click();
    await expect(notice).toHaveCount(0);
    expect(await page.evaluate(() => window.__qmMockLog?.stackingSets)).toEqual(["dependencies"]);
    await expect(page.getByRole("combobox", { name: /Code at shared lines/ })).toContainText("Dependencies first (recommended)");
  });
});

import { expect, test, type Page } from "./fixtures";

/** The mock's pending update shows a toast that stays until dismissed; it covers the corner. */
async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await expect(ready).toHaveCount(0);
}

function modDetails(page: Page) {
  return page.getByRole("complementary", { name: "Mod details" });
}

test.describe("compatibility mods", () => {
  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { compatMod: true }));
    await page.goto("/");
    await expect(page.getByRole("row", { name: "AI Compat" })).toBeVisible();
    await dismissReady(page);
  });

  test("a compat mod shows what it changes and warns about what QuarterMaster ignores", async ({ page }) => {
    await page.getByRole("row", { name: "AI Compat" }).click();
    const detail = modDetails(page);
    await detail.getByRole("tab", { name: "Patches" }).click();
    const ignored = detail.getByRole("list", { name: "Ignored changes" });
    await expect(ignored).toContainText("AI Compat lists a change to Vehicle Pack's patch but does not require Vehicle Pack; QuarterMaster ignores it.");
    await expect(ignored).toContainText("AI Compat places code inside Tactical HUD's change but does not require Tactical HUD; QuarterMaster uses its own line.");
    const section = detail.getByRole("region", { name: "Changes to other mods" });
    await expect(section.getByRole("heading", { name: "Changes patches of: AI Tweaks" })).toBeVisible();
    await expect(section.getByRole("list", { name: "Changes it makes" })).toContainText("AI Compat changes ai-tweaks:ai-init: order.");
  });

  test("the changed patch says who changed it, and the ignored one still runs", async ({ page }) => {
    await page.getByRole("row", { name: "AI Tweaks" }).click();
    const detail = modDetails(page);
    await detail.getByRole("tab", { name: "Patches" }).click();
    await expect(detail.getByRole("listitem").filter({ hasText: "AI init" }).getByText("Changed by AI Compat")).toBeVisible();
    await expect(detail.getByRole("listitem").filter({ hasText: "AI overlay" }).getByText(/Changed by/)).toHaveCount(0);

    await page.getByRole("row", { name: "Vehicle Pack" }).click();
    await detail.getByRole("tab", { name: "Patches" }).click();
    const init = detail.getByRole("listitem").filter({ hasText: "Vehicle init" });
    await expect(init.getByText("Applied")).toBeVisible();
    await expect(init.getByText(/Changed by/)).toHaveCount(0);

    // The inspector of the changed patch.
    await page.getByRole("tab", { name: "Patches" }).first().click();
    await page.getByRole("list", { name: "Changed files" }).getByRole("button", { name: /main\.lua/ }).click();
    await page.getByRole("list", { name: "Patches in application order" }).getByRole("button", { name: /AI init/ }).click();
    const inspector = page.getByRole("region", { name: "Patch details" });
    await expect(inspector.getByRole("heading", { name: "AI init" })).toBeVisible();
    await expect(inspector.getByText("Changed by AI Compat")).toBeVisible();
    await expect(inspector.getByRole("list", { name: "Changes by compatibility patches" })).toContainText("AI Compat changes ai-tweaks:ai-init: order");
  });
});

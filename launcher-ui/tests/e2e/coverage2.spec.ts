// Two components no other spec mounts: the mod details' Security tab and the line rules
// notice.
import { expect, test, type Page } from "./fixtures";

async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
}

test("the Security tab shows a mod's scan findings, and none for a mod without", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("row", { name: "AI Tweaks" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("tab", { name: "Security" }).click();
  await expect(detail).toContainText("Runs code built at runtime");
  await expect(detail.getByText("ai.lua:12")).toBeVisible();
  await expect(detail).toContainText("local f = loadstring(src)");
  await expect(detail).not.toContainText("High risk");

  await page.getByRole("row", { name: "GCore" }).click();
  await detail.getByRole("tab", { name: "Security" }).click();
  await expect(detail).toContainText("No risky capabilities found.");
});

test.describe("a profile from before the newer line rules", () => {
  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { lineRulesUnseen: true }));
  });

  test("is asked in the Patches tab, can review the change, and the answer hides the notice", async ({ page }) => {
    await page.goto("/");
    await dismissReady(page);
    await page.getByRole("tab", { name: "Patches" }).first().click();
    const notice = page.locator(".line-rules-notice");
    await expect(notice).toContainText("This changes 2 places in this profile.");
    await notice.getByRole("button", { name: "Review" }).click();
    await expect(notice.getByRole("list", { name: "What changes" })).toContainText("Compass, Minimap");
    await notice.getByRole("button", { name: "Keep the older order" }).click();
    await expect(notice).toHaveCount(0);
  });
});

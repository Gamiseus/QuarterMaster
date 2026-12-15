import { expect, test, type Page } from "./fixtures";

async function ready(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

test.describe("wide window", () => {
  test.use({ viewport: { width: 1440, height: 800 } });

  test("detail_header_stays_while_body_scrolls", async ({ page }) => {
    await ready(page);
    await page.getByRole("row", { name: "Vehicle Pack" }).click();
    const detail = page.getByRole("complementary", { name: "Mod details" });
    const heading = detail.getByRole("heading", { level: 2, name: "Vehicle Pack" });
    await expect(heading).toBeVisible();
    const body = detail.getByRole("region", { name: "Overview" });
    await body.evaluate((el) => (el.scrollTop = el.scrollHeight));
    // In one column the mod's files close the tab, after the readme.
    await expect(detail.getByRole("button", { name: "View file README.md" })).toBeInViewport();
    await expect(detail.getByRole("heading", { name: "Vehicle 12" })).not.toBeInViewport();
    await expect(heading).toBeInViewport();
    await expect(page.getByRole("tab", { name: "Overview" })).toBeInViewport();
  });

  test("list column has a maximum width and the detail takes the rest", async ({ page }) => {
    await ready(page);
    const list = page.getByRole("grid");
    const detail = page.getByRole("complementary", { name: "Mod details" });
    const listBox = await list.boundingBox();
    const detailBox = await detail.boundingBox();
    expect(listBox!.width).toBeLessThanOrEqual(760);
    expect(detailBox!.width).toBeGreaterThanOrEqual(420);
  });

  test("the splitter resizes the columns and is remembered", async ({ page }) => {
    await ready(page);
    const sep = page.getByRole("separator", { name: "Resize the mod list" });
    const before = Number(await sep.getAttribute("aria-valuenow"));
    await sep.focus();
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("ArrowLeft");
    await expect(sep).toHaveAttribute("aria-valuenow", String(before - 32));
    await page.reload();
    await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
    await expect(page.getByRole("separator", { name: "Resize the mod list" })).toHaveAttribute(
      "aria-valuenow",
      String(before - 32),
    );
    await page.getByRole("separator", { name: "Resize the mod list" }).dblclick();
    await expect(page.getByRole("separator", { name: "Resize the mod list" })).toHaveAttribute("aria-valuenow", String(before));
  });
});

test.describe("narrow window", () => {
  test.use({ viewport: { width: 1024, height: 700 } });

  test("narrow_window_opens_detail_overlay", async ({ page }) => {
    await ready(page);
    await expect(page.getByRole("complementary", { name: "Mod details" })).toHaveCount(0);
    const row = page.getByRole("row", { name: "Vehicle Pack" });
    await row.click();
    const overlay = page.getByRole("dialog", { name: "Mod details" });
    await expect(overlay.getByRole("heading", { level: 2, name: "Vehicle Pack" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(overlay).toBeHidden();
    await expect(row).toBeFocused();
    await row.click();
    await expect(overlay).toBeVisible();
    await overlay.getByRole("button", { name: "Close details" }).click();
    await expect(overlay).toBeHidden();
  });

  test("filter bar actions collapse into More", async ({ page }) => {
    await ready(page);
    await expect(page.getByRole("button", { name: "Add mod" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Add separator" })).toHaveCount(0);
    await page.getByRole("button", { name: "More actions" }).first().click();
    await expect(page.getByRole("menuitem", { name: "Add separator" })).toBeVisible();
  });
});

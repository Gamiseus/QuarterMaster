import { expect, test } from "@playwright/test";

test("every page opens without an error", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible({ timeout: 20_000 });
  const nav = page.getByRole("navigation", { name: "Main" });
  for (const name of ["Mods", "Browse", "Patches", "Saves", "Diagnostics", "Settings"]) {
    const button = nav.getByRole("button", { name, exact: true });
    await button.click();
    await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
  }
  await nav.getByRole("button", { name: "QM Engine" }).click();
  await page.waitForURL(/window=engine/);
  await expect(page.getByRole("heading", { level: 1, name: "QM Engine" })).toBeVisible();
  await expect(page.locator(".toast.error")).toHaveCount(0);
  expect(errors).toEqual([]);
});

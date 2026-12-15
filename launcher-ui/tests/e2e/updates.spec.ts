import { expect, test } from "./fixtures";

test("updating a mod from the detail panel installs the new version", async ({ page }) => {
  await page.goto("/");
  const row = page.getByRole("row", { name: "GMenu" });
  await expect(row).toBeVisible();
  await expect(page.getByRole("button", { name: "Update all (1)" })).toBeVisible();
  await row.click();

  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("button", { name: "Update to 1.3.0" }).click();
  await expect(page.getByText("Updated GMenu to 1.3.0.")).toBeVisible();
  await expect(detail.getByText("Version 1.3.0", { exact: true })).toBeVisible();
  await expect(detail.getByRole("button", { name: "Update to 1.3.0" })).toBeHidden();
  await expect(page.getByRole("button", { name: /Update all/ })).toBeHidden();
});

test("installing from Browse adds the mod to the Installed tab", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("tab", { name: "Browse" }).click();

  await page.getByRole("textbox", { name: "Search the catalog" }).fill("hud");
  const card = page.getByRole("article", { name: "HUD Compass" });
  await expect(card).toBeVisible();
  await expect(page.getByRole("article", { name: "Field Rations" })).toBeHidden();
  await expect(page.getByRole("article", { name: "Tactical HUD" }).getByText("Installed 2.0.1")).toBeVisible();
  await card.getByRole("button", { name: "Install" }).click();
  await expect(page.getByText("Installed HUD Compass.")).toBeVisible();
  await expect(card.getByText("Installed 1.4.0")).toBeVisible();

  await page.getByRole("tab", { name: "Installed" }).click();
  await expect(page.getByRole("row", { name: "HUD Compass" })).toBeVisible();
});

test("the Nexus entry opens its page and a filter with no match offers to clear it", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("tab", { name: "Browse" }).click();
  const nexus = page.getByRole("article", { name: "Mud and Blood on Nexus Mods" });
  await expect(nexus.getByRole("button", { name: "Open page" })).toBeVisible();
  await expect(page.getByRole("article", { name: "Night Ops" }).getByRole("button", { name: "Install" })).toBeDisabled();
  await expect(page.getByText("No download for this entry.")).toBeVisible();

  await page.getByRole("textbox", { name: "Search the catalog" }).fill("zzz");
  await expect(page.getByText("No mods match.")).toBeVisible();
  await page.getByRole("button", { name: "Clear filters" }).click();
  await expect(nexus).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Search the catalog" })).toHaveValue("");
});

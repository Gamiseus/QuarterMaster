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

test("a beta can be picked from a mod's versions on Browse", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("tab", { name: "Browse" }).click();
  const card = page.getByRole("article", { name: "HUD Compass" });
  // Field Rations has one release: no Versions button.
  await expect(page.getByRole("article", { name: "Field Rations" }).getByRole("button", { name: "Versions" })).toHaveCount(0);
  await card.getByRole("button", { name: "Versions" }).click();

  const dialog = page.getByRole("dialog", { name: "HUD Compass: versions" });
  const rows = dialog.getByRole("listitem");
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(0)).toContainText("1.5.0-beta.1");
  await expect(rows.nth(0)).toContainText("Beta");
  await expect(rows.nth(1)).toContainText("1.4.0");
  await expect(rows.nth(1)).toContainText("Latest");
  await expect(rows.nth(2)).toContainText("1.3.0");
  if (process.env.QM_PREVIEW) await page.screenshot({ path: process.env.QM_PREVIEW });

  await rows.nth(0).getByRole("button", { name: "Install 1.5.0-beta.1" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText("Installed HUD Compass.")).toBeVisible();
  await expect(card.getByText("Installed 1.5.0-beta.1")).toBeVisible();
  // Reopened: the version there is reads Reinstall, and the dialog says a pick goes beside it.
  await card.getByRole("button", { name: "Versions" }).click();
  await expect(dialog.getByText("It goes beside the version you have")).toBeVisible();
  await expect(rows.nth(0).getByRole("button", { name: "Reinstall" })).toBeVisible();
  await expect(rows.nth(1).getByRole("button", { name: "Install 1.4.0" })).toBeVisible();
  if (process.env.QM_PREVIEW_AFTER) await page.screenshot({ path: process.env.QM_PREVIEW_AFTER });
});

test("Browse says in a sentence why a mod is not loaded, once for all its versions", async ({ page }) => {
  const why = "is for Mud and Blood before 1.0 and can be removed: 1.0 keeps saves small itself, and a battle saved with SaveGuard 1.0.1 or older does not load there";
  await page.addInitScript((all) => (window.__qmMockInit = { hudCompassSkipped: { all } }), why);
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("tab", { name: "Browse" }).click();
  const card = page.getByRole("article", { name: "HUD Compass" });
  await expect(card.getByText(`HUD Compass ${why}.`, { exact: true })).toBeVisible();
  if (process.env.QM_PREVIEW_SKIP) {
    await page.setViewportSize({ width: 2000, height: 1088 });
    await page.screenshot({ path: `${process.env.QM_PREVIEW_SKIP}-card.png` });
  }
  await card.getByRole("button", { name: "Versions" }).click();
  const dialog = page.getByRole("dialog", { name: "HUD Compass: versions" });
  await expect(dialog.getByText(why)).toHaveCount(1);
  // The rows keep their dates.
  await expect(dialog.getByRole("listitem").nth(2)).toContainText("30 Aug 2026");
  if (process.env.QM_PREVIEW_SKIP) await page.screenshot({ path: `${process.env.QM_PREVIEW_SKIP}-all.png` });
});

test("a version this QuarterMaster cannot load says so under its row", async ({ page }) => {
  const old = "needs QuarterMaster 99.0.0 or newer (this is 3.3.0)";
  await page.addInitScript((o) => (window.__qmMockInit = { hudCompassSkipped: { old: o } }), old);
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("tab", { name: "Browse" }).click();
  const card = page.getByRole("article", { name: "HUD Compass" });
  await expect(card.getByText(old)).toHaveCount(0);
  await card.getByRole("button", { name: "Versions" }).click();
  const row = page.getByRole("dialog", { name: "HUD Compass: versions" }).getByRole("listitem").nth(2);
  await expect(row).toContainText(`HUD Compass 1.3.0 ${old}.`);
  await expect(row).toContainText("30 Aug 2026");
  if (process.env.QM_PREVIEW_SKIP) await page.screenshot({ path: `${process.env.QM_PREVIEW_SKIP}-one.png` });
});

test("Browse asks before putting an older version in place of a newer one", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { newerInstalled: true }));
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("tab", { name: "Browse" }).click();
  const card = page.getByRole("article", { name: "Tactical HUD" });
  await expect(card.getByText("Installed 2.1.0")).toBeVisible();
  await expect(card.getByText("2.0.1", { exact: true })).toBeVisible();
  await expect(card.getByRole("button", { name: "Reinstall" })).toHaveCount(0);

  // Asked first; Cancel installs nothing.
  await card.getByRole("button", { name: "Install older version" }).click();
  const dialog = page.getByRole("dialog", { name: "Install the older Tactical HUD?" });
  await expect(dialog).toContainText("older than the 2.1.0 you have");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toBeHidden();
  await expect(card.getByText("Installed 2.1.0")).toBeVisible();

  // Confirmed, it installs.
  await card.getByRole("button", { name: "Install older version" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Install 2.0.1" }).click();
  await expect(page.getByText("Installed Tactical HUD.")).toBeVisible();
  await expect(card.getByText("Installed 2.0.1")).toBeVisible();
  await expect(card.getByRole("button", { name: "Reinstall" })).toBeVisible();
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

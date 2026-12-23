import { expect, test, type Page } from "./fixtures";

async function boot(page: Page, init: Record<string, unknown> = {}) {
  await page.addInitScript((i) => {
    window.__qmMockInit = i as never;
  }, init);
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

async function openSettings(page: Page) {
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
}

test("copies of old Mods folders are listed with their size and can be deleted", async ({ page }) => {
  await boot(page, { leftovers: true });
  await openSettings(page);
  // The Backups card has a row for them only while there are some; Review opens the list.
  await expect(page.getByTestId("leftover-row")).toContainText("2 copies use 2.18 GB.");
  await page.getByRole("button", { name: "Review the copies of old Mods folders" }).click();
  await expect(page.getByTestId("leftover-total")).toHaveText("2 copies use 2.18 GB.");
  const copies = page.getByTestId("leftover-backup");
  await expect(copies).toHaveCount(2);
  await expect(copies.first()).toContainText("1.50 GB, 4821 files");
  await expect(copies.first()).toContainText("Holds: GCore, OldTest, qm");
  await copies.first().getByRole("button", { name: /^Delete the copy/ }).click();
  const dialog = page.getByRole("dialog", { name: "Delete this copy?" });
  await expect(dialog).toContainText("cannot be undone");
  await dialog.getByRole("button", { name: "Delete" }).click();
  await expect(copies).toHaveCount(1);
  await expect(page.getByTestId("leftover-total")).toHaveText("1 copy uses 700.0 MB.");
});

test("with no copies the Backups card has no row for them", async ({ page }) => {
  await boot(page);
  await openSettings(page);
  await expect(page.getByRole("button", { name: "Open the backups folder" })).toBeVisible();
  await expect(page.getByTestId("leftover-row")).toHaveCount(0);
});

test("game window values are applied and can go back to the game's", async ({ page }) => {
  await boot(page);
  await openSettings(page);
  const apply = page.getByRole("button", { name: "Apply", exact: true });
  await expect(apply).toBeDisabled();
  // The size needs Sharp picture.
  await expect(page.getByRole("spinbutton", { name: "Window width" })).toBeDisabled();
  await expect(page.getByRole("combobox", { name: /^Resizable window/ })).toBeDisabled();
  await page.getByRole("combobox", { name: /^Sharp picture/ }).click();
  await page.getByRole("option", { name: "On", exact: true }).click();
  await page.getByRole("spinbutton", { name: "Window width" }).fill("1920");
  await page.getByRole("spinbutton", { name: "Window height" }).fill("1080");
  await page.getByRole("combobox", { name: /^VSync/ }).click();
  await page.getByRole("option", { name: "Off" }).click();
  await apply.click();
  await expect(page.getByText("Saved. The Game window settings mod is on in this profile.")).toBeVisible();
  await expect(apply).toBeDisabled();
  await expect(page.getByRole("combobox", { name: /^Sharp picture/ })).toContainText("On");
  await expect(page.getByRole("spinbutton", { name: "Window width" })).toHaveValue("1920");
  await page.getByRole("button", { name: "Use the game's values" }).click();
  await expect(page.getByText("The game window is back to the game's own values.")).toBeVisible();
  await expect(page.getByRole("spinbutton", { name: "Window width" })).toHaveValue("");
});

test("the Library and Workspace switch shows only with a workspace folder and asks before switching", async ({ page }) => {
  await boot(page);
  const source = page.getByTestId("mods-source");
  await expect(source.getByRole("button", { name: "Library" })).toHaveAttribute("aria-pressed", "true");
  await source.getByRole("button", { name: "Workspace" }).click();
  const dialog = page.getByRole("dialog", { name: "Switch to your workspace mods?" });
  await expect(dialog).toContainText("The launcher starts again");
  await dialog.getByRole("button", { name: "Switch and restart" }).click();
  await expect(source.getByRole("button", { name: "Workspace" })).toHaveAttribute("aria-pressed", "true");

  // In workspace mode the folder cannot be changed under the launcher.
  await openSettings(page);
  const ws = page.getByRole("group", { name: "Workspace mods folder" });
  await expect(ws.getByRole("button", { name: "Clear" })).toBeDisabled();
  await source.getByRole("button", { name: "Library" }).click();
  await page.getByRole("dialog", { name: "Switch to the library mods?" }).getByRole("button", { name: "Switch and restart" }).click();
  await ws.getByRole("button", { name: "Clear" }).click();
  await expect(source).toHaveCount(0);
});

test("the game's files can be written into the workspace folder", async ({ page }) => {
  await boot(page);
  await openSettings(page);
  await page.getByRole("button", { name: "Write the game's files here" }).click();
  await expect(page.getByText("Wrote 1284 game files to _game_dump in the workspace mods folder.")).toBeVisible();
});

test("a mod with two installed versions has a version picker in the list", async ({ page }) => {
  await boot(page, { twoVersions: true });
  // Only a mod with more than one version gets the picker.
  await expect(page.getByRole("combobox", { name: /^Version of / })).toHaveCount(1);
  await page.getByRole("combobox", { name: /Version of GCore/ }).click();
  await page.getByRole("option", { name: "1.0.0" }).click();
  await expect(page.getByText("GCore now uses version 1.0.0 in this profile.")).toBeVisible();
  await expect(page.getByRole("combobox", { name: /Version of GCore/ })).toContainText("1.0.0");
});

test("a conflict outside the files can be viewed, dismissed and shown again", async ({ page }) => {
  await boot(page, { unlistedConflicts: true });
  const badge = page.getByTestId("health-summary");
  const before = Number((await badge.textContent())?.match(/\d+/)?.[0]);
  await page.getByRole("tab", { name: "Patches" }).click();
  const notes = page.getByTestId("patch-notes");
  await expect(notes).toContainText("2 conflicts outside the files");
  await notes.getByRole("button", { name: "Show" }).click();

  await notes.getByRole("button", { name: "View includes/ser.lua" }).click();
  const view = page.getByTestId("file-view");
  await expect(view).toContainText("The game's file: includes/ser.lua");
  await expect(view.locator("pre")).toContainText("function M.update(dt)");
  await page.getByRole("dialog").getByRole("button", { name: "Close", exact: true }).last().click();

  await page.getByTestId("unlisted-conflicts").getByRole("button", { name: "Dismiss" }).first().click();
  await expect(notes).toContainText("1 conflict outside the files, 1 dismissed conflict");
  await expect(badge).toHaveText(`${before - 1} conflicts`);
  const gone = page.getByTestId("dismissed-conflicts");
  await gone.getByRole("button", { name: "Show" }).click();
  await gone.getByRole("button", { name: "Show again" }).click();
  await expect(notes).toContainText("2 conflicts outside the files");
  await expect(badge).toHaveText(`${before} conflicts`);
});

test("an overlapping sound can be played from each source", async ({ page }) => {
  await boot(page, { assetOverlaps: true });
  await page.getByRole("tab", { name: "Patches" }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Assets" }).click();
  await page.getByRole("button", { name: /Show the/ }).first().click();
  await page.getByRole("button", { name: "View garand1" }).click();
  const view = page.getByTestId("file-view");
  await expect(view.getByRole("group", { name: "Version" }).getByRole("button")).toHaveText(["The game's file", "soundswap", "voicepack"]);
  await view.getByRole("button", { name: "voicepack" }).click();
  await expect(view).toContainText("voicepack: ");
  await expect(view.locator("audio")).toHaveCount(1);
});

test("the diff can wrap long lines, and the choice is remembered", async ({ page }) => {
  await boot(page);
  await page.getByRole("tab", { name: "Patches" }).click();
  const wrap = page.getByRole("button", { name: "Wrap" });
  await expect(wrap).toHaveAttribute("aria-pressed", "false");
  await wrap.click();
  await expect(wrap).toHaveAttribute("aria-pressed", "true");
  await page.reload();
  await page.getByRole("tab", { name: "Patches" }).click();
  await expect(page.getByRole("button", { name: "Wrap" })).toHaveAttribute("aria-pressed", "true");
});

test("a mod's colour in the patch views can be picked and set back", async ({ page }) => {
  await boot(page);
  await page.getByRole("row", { name: "GCore" }).getByText("GCore", { exact: true }).click();
  const colour = page.getByTestId("mod-colour");
  await expect(colour).toContainText("Picked by the launcher.");
  await colour.getByRole("button", { name: "Colour 6" }).click();
  await expect(colour.getByRole("button", { name: "Colour 6" })).toHaveAttribute("aria-pressed", "true");
  await expect(colour).toContainText("Your choice");
  // The patch strip uses it.
  await page.getByRole("tab", { name: "Patches", exact: true }).first().click();
  await expect(page.locator('[data-patch]').first()).toHaveClass(/c6/);
  await page.getByRole("tab", { name: "Installed" }).click();
  await colour.getByRole("button", { name: "Automatic" }).click();
  await expect(colour).toContainText("Picked by the launcher.");
});

test("a file in a mod's file list opens in the viewer", async ({ page }) => {
  await boot(page, { assetMod: true });
  await page.getByRole("row", { name: "SoundSwap" }).getByText("SoundSwap", { exact: true }).click();
  await page.getByRole("button", { name: /^View / }).first().click();
  const view = page.getByTestId("file-view");
  await expect(view).toContainText("SoundSwap: assets/");
});

test("a mod's included files are listed, open and close by folder, and open in the viewer", async ({ page }) => {
  await boot(page);
  await page.getByRole("row", { name: "Vehicle Pack" }).getByText("Vehicle Pack", { exact: true }).click();
  const files = page.getByTestId("mod-files");
  // A small mod starts with its folders open.
  await expect(files.getByRole("button", { name: "View file includes/main.lua" })).toBeVisible();
  await expect(page.getByText(/^\d+ files, [\d.]+ KB$/)).toBeVisible();
  const folder = files.getByRole("button", { name: "Folder includes", exact: true });
  await expect(folder).toHaveAttribute("aria-expanded", "true");
  await folder.click();
  await expect(folder).toHaveAttribute("aria-expanded", "false");
  await expect(files.getByRole("button", { name: "View file includes/main.lua" })).toHaveCount(0);
  await files.getByRole("button", { name: "View file qm.toml" }).click();
  await expect(page.getByTestId("file-view")).toContainText("Vehicle Pack: qm.toml");
});

test("a mod with many files starts with closed folders and can be filtered", async ({ page }) => {
  await boot(page);
  await page.getByRole("row", { name: "GCore" }).getByText("GCore", { exact: true }).click();
  const files = page.getByTestId("mod-files");
  await expect(files.getByRole("button", { name: "Folder includes", exact: true })).toHaveAttribute("aria-expanded", "false");
  await expect(files.getByRole("button", { name: /^View file includes\// })).toHaveCount(0);
  await page.getByRole("button", { name: "Open all" }).click();
  await expect(files.getByRole("button", { name: "View file includes/core/module3.lua" })).toBeVisible();
  await files.getByRole("textbox", { name: "Filter files" }).fill("unit4");
  await expect(files.getByRole("button", { name: /^View file / })).toHaveCount(1);
  await expect(files.getByRole("button", { name: "View file assets/sprites/units/unit4.png" })).toBeVisible();
  await files.getByRole("textbox", { name: "Filter files" }).fill("zzz");
  await expect(files.getByRole("status")).toContainText('No file has "zzz"');
});

test("an installed version that is not needed can be removed from the mod's Overview", async ({ page }) => {
  await boot(page, { twoVersions: true });
  await page.getByRole("row", { name: "GCore" }).getByText("GCore", { exact: true }).click();
  const versions = page.getByTestId("installed-versions");
  await expect(versions.getByRole("listitem")).toHaveCount(2);
  await expect(versions.getByRole("listitem").first()).toContainText("Used by this profile");
  await versions.getByRole("button", { name: "Remove version 1.0.0" }).click();
  const confirm = page.getByRole("dialog", { name: "Remove version 1.0.0?" });
  await expect(confirm).toContainText("goes back to the newest installed version");
  await confirm.getByRole("button", { name: "Remove version" }).click();
  await expect(page.getByText("Removed version 1.0.0 of GCore.")).toBeVisible();
  // One version left: no list to manage, and no picker in the mod list.
  await expect(versions).toHaveCount(0);
  await expect(page.getByRole("combobox", { name: /^Version of / })).toHaveCount(0);
});

test("a readme opens with its lines wrapped, code keeps its lines", async ({ page }) => {
  await boot(page);
  await page.getByRole("row", { name: "Vehicle Pack" }).getByText("Vehicle Pack", { exact: true }).click();
  const files = page.getByTestId("mod-files");
  await files.getByRole("button", { name: "View file README.md" }).click();
  const view = page.getByTestId("file-view");
  await expect(view.locator("pre")).toHaveCSS("white-space", "pre-wrap");
  await page.getByRole("button", { name: "Close", exact: true }).last().click();
  await files.getByRole("button", { name: "View file qm.toml" }).click();
  await expect(view.locator("pre")).toHaveCSS("white-space", "pre");
});

test("a newer QuarterMaster is offered, installed with one button, and can be put back", async ({ page }) => {
  await boot(page, { launcherUpdate: true });
  await expect(page.getByText("QuarterMaster 9.9.0 is available.")).toBeVisible();
  await openSettings(page);
  const own = page.getByTestId("launcher-update");
  await expect(own).toContainText("Version 9.9.0 is available.");
  await expect(own.getByRole("button", { name: "Go back to the previous version" })).toHaveCount(0);
  await own.getByRole("button", { name: "Update and restart" }).click();
  await expect(own).toContainText("Up to date.");
  const log = () => page.evaluate(() => window.__qmMockLog!.launcherUpdates);
  expect(await log()).toEqual(["install", "apply"]);

  await own.getByRole("button", { name: "Go back to the previous version" }).click();
  const confirm = page.getByRole("dialog", { name: "Go back to the previous version?" });
  await expect(confirm).toContainText("Your mods, profiles and saves are not changed.");
  await confirm.getByRole("button", { name: "Go back and restart" }).click();
  await expect.poll(log).toEqual(["install", "apply", "rollback"]);
});

test("with no newer QuarterMaster the card says it is up to date or not checked", async ({ page }) => {
  await boot(page);
  await openSettings(page);
  const own = page.getByTestId("launcher-update");
  await expect(own).toContainText("QuarterMaster 1.0.0-mock");
  await expect(own.getByRole("button")).toHaveCount(0);
});

test("a mod update keeps the old version only when the setting says so", async ({ page }) => {
  await boot(page);
  await openSettings(page);
  await page.getByRole("switch", { name: "Keep the old version when a mod updates" }).click();
  await expect
    .poll(() => page.evaluate(() => window.__qmMockLog!.settingsPatches.at(-1)?.keep_old_mod_versions))
    .toBe(true);
  await page.getByRole("button", { name: "Mods", exact: true }).click();
  await page.getByRole("button", { name: /^Update all/ }).click();
  // Both versions are installed, so the mod list offers the picker.
  await expect(page.getByRole("combobox", { name: /Version of GMenu/ })).toBeVisible();
});

test("a mod's patches are listed under the groups their author gave them", async ({ page }) => {
  await boot(page);
  await page.getByRole("row", { name: "GCore" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("tab", { name: "Patches" }).click();
  await expect(detail.getByTestId("patch-group")).toHaveText(["Startup", "AI"]);
  // A mod whose patches have no group shows no labels.
  await page.getByRole("row", { name: "GMenu" }).click();
  await detail.getByRole("tab", { name: "Patches" }).click();
  await expect(detail.getByText("Menu entry", { exact: true })).toBeVisible();
  await expect(detail.getByTestId("patch-group")).toHaveCount(0);
});

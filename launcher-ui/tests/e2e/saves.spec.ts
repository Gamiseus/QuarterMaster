import { expect, test, type Page } from "./fixtures";

async function openSaves(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("button", { name: "Saves" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Saves" })).toBeVisible();
}

test("switching to another slot changes the title-bar chip", async ({ page }) => {
  await openSaves(page);
  await expect(page.getByTestId("save-slot-chip")).toHaveText("Main Campaign");
  await expect(page.getByText("Campaign day")).toBeVisible();
  await page.getByRole("option", { name: /Ironman/ }).click();
  await page.getByRole("button", { name: "Switch to this slot" }).click();
  await expect(page.getByTestId("save-slot-chip")).toHaveText("Ironman");
  await expect(page.getByRole("button", { name: "Switch to this slot" })).toBeDisabled();
});

test("a switch refused while the game runs shows the banner", async ({ page }) => {
  await openSaves(page);
  await page.getByTestId("launch-button").click();
  await expect(page.getByTestId("launch-button")).toHaveText("Running", { timeout: 5000 });
  await page.getByRole("option", { name: /Ironman/ }).click();
  const switchButton = page.getByRole("button", { name: "Switch to this slot" });
  await expect(switchButton).toBeDisabled();
  await expect(page.getByText("Close the game to switch slots.")).toBeVisible();

  // A stale "idle" in the UI: the backend still refuses, and the banner explains.
  await page.evaluate(() =>
    window.__qmMockEmit!({ type: "game_status_changed", status: { stage: { stage: "idle" }, profile_id: null, is_modded: false } }),
  );
  await switchButton.click();
  await expect(page.getByText("The game is running. Close it to change mods.")).toBeVisible();
  await expect(page.getByTestId("save-slot-chip")).toHaveText("Main Campaign");
});

test("creating and deleting a backup", async ({ page }) => {
  await openSaves(page);
  await page.getByRole("tab", { name: "Backups" }).click();
  await expect(page.getByText("Before the river crossing")).toBeVisible();
  await page.getByRole("button", { name: "Back up now" }).click();
  const dialog = page.getByRole("dialog", { name: "Back up Main Campaign" });
  await dialog.getByRole("textbox", { name: "Label" }).fill("Night before the push");
  await dialog.getByRole("button", { name: "Back up" }).click();
  const row = page.getByRole("listitem").filter({ hasText: "Night before the push" });
  await expect(row).toBeVisible();

  await row.getByRole("button", { name: "Delete" }).click();
  const confirm = page.getByRole("dialog", { name: "Delete this backup?" });
  await confirm.getByRole("button", { name: "Delete" }).click();
  await expect(row).toBeHidden();
  await expect(page.getByText("Before the river crossing")).toBeVisible();
});

test("a new slot can be renamed, locked against a modded profile, unlocked and deleted", async ({ page }) => {
  await openSaves(page);
  await page.getByRole("button", { name: "New slot" }).click();
  let dialog = page.getByRole("dialog", { name: "New save slot" });
  await dialog.getByLabel("Slot name").fill("Test run");
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Test run" })).toBeVisible();

  await page.getByRole("button", { name: "More slot actions" }).click();
  await page.getByRole("menuitem", { name: "Rename..." }).click();
  dialog = page.getByRole("dialog", { name: "Rename Test run" });
  await dialog.getByLabel("Slot name").fill("Practice");
  await dialog.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Practice" })).toBeVisible();

  // Locked: the modded Default profile cannot switch onto it.
  await page.getByRole("button", { name: "Lock as vanilla" }).click();
  await expect(page.getByRole("option", { name: /Practice/ }).getByText("Locked")).toBeVisible();
  await page.getByRole("button", { name: "Switch to this slot" }).click();
  await expect(page.getByText(/locked as vanilla, and the active profile loads mods\. Pick another slot, or unlock this one\./)).toBeVisible();
  await expect(page.getByTestId("save-slot-chip")).toHaveText("Main Campaign");

  await page.getByRole("button", { name: "Unlock" }).click();
  dialog = page.getByRole("dialog", { name: "Unlock Practice?" });
  await expect(dialog.getByText("Loading this save with mods marks it as modded for good.")).toBeVisible();
  await dialog.getByRole("button", { name: "Unlock" }).click();
  await expect(page.getByRole("button", { name: "Lock as vanilla" })).toBeVisible();

  await page.getByRole("button", { name: "More slot actions" }).click();
  await page.getByRole("menuitem", { name: "Delete..." }).click();
  dialog = page.getByRole("dialog", { name: "Delete Practice?" });
  await dialog.getByRole("button", { name: "Delete" }).click();
  await expect(page.getByRole("option", { name: /Practice/ })).toHaveCount(0);
});

test("the dossier export sends the text through the save dialog", async ({ page }) => {
  await openSaves(page);
  await expect(page.getByText("Campaign day")).toBeVisible();
  await page.getByRole("button", { name: "More slot actions" }).click();
  await page.getByRole("menuitem", { name: "Export dossier" }).click();
  await expect(page.getByText("Saved the dossier as Main Campaign dossier.txt.")).toBeVisible();
  const exports = await page.evaluate(() => window.__qmMockLog!.dossierExports);
  expect(exports).toHaveLength(1);
  expect(exports[0].text).toContain("CLASSIC");
});


test("values a removed mod left in a save are cleaned up on request", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { saveLeftover: true }));
  await openSaves(page);
  await expect(page.getByTestId("save-leftover")).toHaveCount(0);
  await page.getByRole("option", { name: /Ironman/ }).click();
  const note = page.getByTestId("save-leftover");
  await expect(note).toContainText("This save has 3 values from mods no profile on this slot loads: old_perks, trench_kit.");

  await note.getByRole("button", { name: "Clean up..." }).click();
  const dialog = page.getByRole("dialog", { name: "Clean up Ironman?" });
  await expect(dialog.getByTestId("cleanup-kept")).toContainText("sharedStash (from old_perks, trench_kit)");
  await expect(dialog).toContainText("A backup is made first.");
  // Untick one: only the other is removed.
  await dialog.getByRole("checkbox", { name: "trenchKit (from trench_kit)" }).click();
  await dialog.getByRole("button", { name: "Clean up" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Removed 1 value from Ironman. A backup was made first.")).toBeVisible();
  await expect(note).toContainText("This save has 2 values");
  await page.getByRole("tab", { name: "Backups" }).click();
  await expect(page.getByText("Before clean up")).toBeVisible();
});

test("a mod's QM.Save data is listed in the dossier and removed on request", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { modSave: true }));
  await openSaves(page);
  const list = page.getByTestId("save-mod-data");
  await expect(list).toContainText("field_diary");
  await expect(list).toContainText("1 key: entries (not among the mods last used)");
  await expect(list).toContainText("2 keys: best_streak, kills");

  await list.getByRole("listitem").filter({ hasText: "field_diary" }).getByRole("button", { name: "Remove..." }).click();
  const dialog = page.getByRole("dialog", { name: "Remove the data of field_diary?" });
  await expect(dialog).toContainText("A backup is made first.");
  await dialog.getByRole("button", { name: "Remove" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Removed the data of field_diary from Main Campaign. A backup was made first.")).toBeVisible();
  await expect(list).not.toContainText("field_diary");
  await expect(list).toContainText("gcore");
});

test("after a launch without the profile's mods the save can go back", async ({ page }) => {
  await page.addInitScript(() => {
    window.__qmMockInit = { putBack: true };
  });
  await page.goto("/");
  const dialog = page.getByRole("dialog", { name: "Put the save back?" });
  await expect(dialog).toContainText("was backed up before the last launch");
  await dialog.getByRole("button", { name: "Put the save back" }).click();
  await expect(dialog).toHaveCount(0);
});

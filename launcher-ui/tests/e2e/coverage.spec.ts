// Screens and dialogs no other spec opens: share codes, the Maps view, the Launch settings,
// the Saves Soldiers tab and separators.
import { expect, test, type Page } from "./fixtures";

async function boot(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

test("a profile's share code is copied and imported as a new profile", async ({ page }) => {
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await boot(page);
  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitem", { name: "Manage profiles" }).click();
  const manage = page.getByRole("dialog", { name: "Manage profiles" });
  await manage.getByRole("button", { name: "Copy share code" }).click();
  await expect(page.getByText("Share code copied.")).toBeVisible();
  const code = await page.evaluate(() => navigator.clipboard.readText());
  expect(code).toMatch(/^QM2-/);
  // Mods not in Browse can't come with a code: the dialog names them.
  const share = page.getByRole("dialog", { name: "Share code" });
  await expect(share.getByRole("note")).toContainText("Export a modpack");
  await page.keyboard.press("Escape");
  await expect(share).toHaveCount(0);
  // Focus is back in Manage profiles, and the next Escape, at once, closes it.
  expect(await manage.evaluate((d) => d.contains(document.activeElement))).toBe(true);
  await page.keyboard.press("Escape");
  await expect(manage).toHaveCount(0);

  await page.getByTestId("profile-picker").click();
  await page.getByRole("menuitem", { name: "Import share code" }).click();
  const dialog = page.getByRole("dialog", { name: "Import share code" });
  await dialog.getByRole("textbox", { name: "Share code" }).fill(code);
  await expect(dialog.getByRole("list", { name: "Mods in this profile" }).getByText("GCore")).toBeVisible();
  await dialog.getByRole("textbox", { name: "Profile name" }).fill("From a friend");
  await dialog.getByRole("button", { name: "Import" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Imported From a friend. Switch to it from the profile menu.")).toBeVisible();
  await page.getByTestId("profile-picker").click();
  await expect(page.getByRole("menuitemcheckbox", { name: /From a friend/ })).toBeVisible();
});

test("links and modpack files opened from Windows open their import dialogs on any screen", async ({ page }) => {
  // The launcher was started by a share code link: the import opens with the code read.
  const code = `QM2-${Buffer.from(JSON.stringify({ name: "Link Pack", enabled_mods: ["gcore"] })).toString("base64")}`;
  await page.addInitScript((c) => (window.__qmMockInit = { open: [{ kind: "share_code", code: c }] }), code);
  await boot(page);
  const shared = page.getByRole("dialog", { name: "Import share code" });
  await expect(shared.getByRole("textbox", { name: "Share code" })).toHaveValue(code);
  await expect(shared.getByRole("list", { name: "Mods in this profile" }).getByText("GCore")).toBeVisible();
  await expect(shared.getByRole("textbox", { name: "Profile name" })).toHaveValue("Link Pack");
  await page.keyboard.press("Escape");
  await expect(shared).toHaveCount(0);

  // A modpack file opened while the launcher runs, on another screen.
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Saves", exact: true }).click();
  await page.evaluate(() => window.__qmMockOpen!([{ kind: "modpack", path: "C:\\Packs\\night.qmpack" }]));
  const pack = page.getByRole("dialog", { name: "Import modpack" });
  await expect(pack.getByRole("textbox", { name: "Profile name" })).toHaveValue("Night Ops");
  await page.keyboard.press("Escape");
  await expect(pack).toHaveCount(0);

  await page.evaluate(() => window.__qmMockOpen!([{ kind: "unknown", link: "qm://somewhere" }]));
  await expect(page.getByText("QuarterMaster can't open this link.")).toBeVisible();
});

test("the Maps view builds a mod's map type and the Campaign's sectors, and another seed", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await boot(page);
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Field Radio/ }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Maps" }).click();
  const maps = page.getByRole("region", { name: "Maps" });
  // The mod's map type first (the mock names it after its key), drawn as the game draws it.
  await expect(maps.getByRole("combobox", { name: "Map" })).toContainText("old city (this mod)");
  const drawing = maps.getByRole("img", { name: /old city \(this mod\), seed 1, as the game draws it/ });
  await expect(drawing).toBeVisible();
  await expect(maps.getByText(/6 buildings, 1 road, 20 trees/)).toBeVisible();
  await expect(maps.getByRole("list", { name: "Checks" }).or(maps.getByText("its plan"))).toBeVisible();
  // Another seed, then one of the game's own maps with its number.
  await maps.getByRole("button", { name: "New seed" }).click();
  await expect(drawing).toHaveCount(0);
  await maps.getByRole("combobox", { name: "Map" }).click();
  // The Campaign's sectors by the game's names, with no number to guess.
  await page.getByRole("option", { name: "Hürtgen Forest (Campaign, steps 137 to 162)" }).click();
  await expect(maps.getByRole("spinbutton", { name: "Map number" })).toHaveCount(0);
  await expect(maps.getByText(/0 buildings, 1 road, 60 trees/)).toBeVisible();
  // What a battle hides until spotted, shown on asking.
  await expect(maps.getByText(/2 enemies, mines or crates hidden until spotted/)).toBeVisible();
  await maps.getByRole("checkbox", { name: "Show hidden" }).click();
  await expect(maps.getByText(/2 enemies, mines or crates shown, though a battle hides them/)).toBeVisible();
  // Something is drawn: the canvas is not one colour.
  const lit = await maps.locator("canvas").evaluate((c: HTMLCanvasElement) => {
    const x = c.getContext("2d");
    if (!x) return 0;
    const d = x.getImageData(0, 0, c.width, c.height).data;
    const seen = new Set<number>();
    for (let i = 0; i < d.length; i += 4 * 97) seen.add((d[i] << 16) | (d[i + 1] << 8) | d[i + 2]);
    return seen.size;
  });
  expect(lit).toBeGreaterThan(3);
});

// The mock keeps its state in memory, so a reload starts over: kept across leaving the screen.
test("the Launch settings change how the game starts and debug mode, and keep them", async ({ page }) => {
  await boot(page);
  await page.getByRole("button", { name: "Settings" }).click();
  const method = page.getByRole("combobox", { name: "Start the game with" });
  await method.click();
  await page.getByRole("option", { name: "Direct" }).click();
  await expect(method).toContainText("Direct");
  const debug = page.getByRole("switch", { name: "Debug mode" });
  const was = await debug.isChecked();
  await debug.click();
  await expect(debug).toBeChecked({ checked: !was });
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Mods", exact: true }).click();
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("combobox", { name: "Start the game with" })).toContainText("Direct");
  await expect(page.getByRole("switch", { name: "Debug mode" })).toBeChecked({ checked: !was });
});

test("a separator is added, renamed and removed", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await boot(page);
  await page.getByRole("button", { name: "Add separator" }).click();
  const add = page.getByRole("dialog", { name: "Add separator" });
  await add.getByRole("textbox", { name: "Name" }).fill("Test Section");
  await add.getByRole("button", { name: /Add/ }).click();
  const row = page.getByRole("row", { name: "Separator Test Section" });
  await expect(row).toBeVisible();
  await row.getByRole("button", { name: "Edit separator" }).click();
  const edit = page.getByRole("dialog", { name: "Edit separator" });
  await edit.getByRole("textbox", { name: "Name" }).fill("Renamed Section");
  await edit.getByRole("button", { name: /Save/ }).click();
  const renamed = page.getByRole("row", { name: "Separator Renamed Section" });
  await expect(renamed).toBeVisible();
  await renamed.getByRole("button", { name: "Remove separator" }).click();
  await page.getByRole("dialog", { name: "Remove separator" }).getByRole("button", { name: "Remove" }).click();
  await expect(renamed).toHaveCount(0);
});

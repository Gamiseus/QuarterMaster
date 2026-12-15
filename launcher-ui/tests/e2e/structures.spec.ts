import { expect, test, type Page } from "./fixtures";

async function boot(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

async function openStructures(page: Page) {
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Field Radio/ }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Structures" }).click();
  await expect(page.getByRole("region", { name: "Open a structure" })).toBeVisible();
}

async function openKey(page: Page, key: string) {
  await page.getByRole("textbox", { name: "Structure name" }).fill(key);
  await page.getByRole("textbox", { name: "Structure name" }).press("Enter");
  await expect(page.getByRole("region", { name: "Structure", exact: true })).toContainText(key);
}

const canvas = (page: Page) => page.getByRole("application", { name: "Structure canvas" });
const zoneCard = (page: Page) => page.getByRole("region", { name: "Zone", exact: true });

/** Drags on the canvas between two points given as fractions of its box. */
async function drag(page: Page, from: [number, number], to: [number, number]) {
  const box = await canvas(page).boundingBox();
  if (!box) throw new Error("no canvas");
  await page.mouse.move(box.x + box.width * from[0], box.y + box.height * from[1]);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * to[0], box.y + box.height * to[1], { steps: 4 });
  await page.mouse.up();
}

/** Types a number into one of the zone card's boxes. */
async function setNum(page: Page, name: string, value: string) {
  const input = zoneCard(page).getByRole("spinbutton", { name, exact: true });
  await input.fill(value);
  await input.press("Enter");
}

async function tool(page: Page, name: string) {
  await page.getByRole("group", { name: "Tool" }).getByRole("button", { name, exact: true }).click();
}

test("a wall and a cover box are drawn on a building, tested and saved into structures.toml", async ({ page }) => {
  await boot(page);
  await openStructures(page);
  await expect(page.getByRole("region", { name: "In this mod" })).toContainText("No structures.toml yet");
  await openKey(page, "church");
  await expect(page.getByRole("region", { name: "Structure", exact: true })).toContainText("A building of the game");
  await expect(page.getByRole("region", { name: "Floor cover" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Save to mod" })).toBeDisabled();

  // A line drawn becomes a wall; its corners are typed exactly.
  await tool(page, "Line");
  await drag(page, [0.3, 0.3], [0.7, 0.3]);
  await expect(zoneCard(page)).toContainText("Zone 1 of 1");
  await setNum(page, "From x", "-100");
  await setNum(page, "From y", "-60");
  await setNum(page, "To x", "100");
  await setNum(page, "To y", "-60");

  // A box drawn becomes cover.
  await tool(page, "Box");
  await drag(page, [0.45, 0.45], [0.55, 0.55]);
  await expect(zoneCard(page)).toContainText("Zone 2 of 2");
  const corners = zoneCard(page).getByRole("spinbutton", { name: /^Corner [xy]$/ });
  for (const [i, v] of ["-20", "-20", "20", "20"].entries()) {
    await corners.nth(i).fill(v);
    await corners.nth(i).press("Enter");
  }
  await expect(zoneCard(page).getByRole("spinbutton", { name: "Cover", exact: true })).toHaveValue("40");
  const zones = page.getByRole("region", { name: "Zones" });
  await expect(zones.getByRole("button")).toHaveText([/1\. Wall, line/, /2\. Cover, box/]);

  // The test: a shooter above the wall, a soldier in the box.
  const box = await page.locator(".zone polygon").nth(1).boundingBox();
  if (!box) throw new Error("no box zone drawn");
  await tool(page, "Test");
  await page.mouse.move(box.x + box.width / 2, box.y - 150);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 4 });
  await page.mouse.up();
  const test_ = page.getByRole("region", { name: "Test" });
  await expect(test_).toContainText("Sight: blocked by 1. Wall, line.");
  // randNbr(100) < 40 stops a hit: 39 of 100.
  await expect(test_).toContainText("Cover 40 from 2. Cover, box: 39% of hits stopped.");
  const pen = test_.getByRole("spinbutton", { name: "Penetration" });
  await pen.fill("15");
  await pen.press("Enter");
  await expect(test_).toContainText("24% of hits stopped.");

  // Undo takes the last corner back; Redo puts it again.
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByRole("button", { name: "Redo" })).toBeEnabled();
  await page.getByRole("button", { name: "Redo" }).click();

  await page.getByRole("button", { name: "Save to mod" }).click();
  const saved = page.getByRole("region", { name: "Save" });
  await expect(saved).toContainText("Saved [church] to structures.toml: 2 zones.");
  await expect(saved).toContainText('Added "structures" to mod.json');
  await saved.getByText("The lines in structures.toml").click();
  await expect(saved.locator("pre")).toContainText('kind = "wall"');
  await expect(saved.locator("pre")).toContainText("line = [[-100, -60], [100, -60]]");
  await expect(saved.locator("pre")).toContainText("box = [-20, -20, 20, 20]");
  await expect(page.getByText("Not saved")).toHaveCount(0);

  // Open another: the mod's list has the profile, and it opens again as saved.
  await page.getByRole("button", { name: "Open another" }).click();
  const list = page.getByRole("region", { name: "In this mod" });
  await expect(list).toContainText("church");
  await expect(list).toContainText("2 zones");
  await list.getByRole("button", { name: /church/ }).click();
  await expect(page.getByRole("region", { name: "Zones" }).getByRole("button")).toHaveCount(2);

  // The Files view shows the file.
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Files" }).click();
  await page.getByRole("treeitem", { name: "structures.toml" }).click();
  await expect(page.getByRole("textbox", { name: /^Editing structures.toml/ })).toContainText("[[church.zones]]");
});

test("a zone's kind, states and facing are set on its card, and Revert and Remove work", async ({ page }) => {
  await boot(page);
  await openStructures(page);
  await openKey(page, "church");
  await tool(page, "Box");
  await drag(page, [0.4, 0.4], [0.6, 0.6]);
  const card = zoneCard(page);
  await card.getByRole("combobox", { name: "Kind" }).click();
  await page.getByRole("option", { name: "Window" }).click();
  await expect(card.getByRole("combobox", { name: "Sight" })).toContainText("As a window (passes)");
  // Only while destroyed: standing and fortified off.
  await card.getByRole("checkbox", { name: "Destroyed (the wreck)" }).check();
  await card.getByRole("checkbox", { name: "Standing" }).uncheck();
  await card.getByRole("checkbox", { name: "Fortified" }).uncheck();
  await expect(card.getByRole("checkbox", { name: "Fortified" })).not.toBeChecked();
  // The last state can't be taken off.
  await card.getByRole("checkbox", { name: "Destroyed (the wreck)" }).click();
  await expect(card.getByRole("checkbox", { name: "Destroyed (the wreck)" })).toBeChecked();

  // Revert goes back to the empty profile.
  await page.getByRole("button", { name: "Revert" }).click();
  await expect(page.getByRole("region", { name: "Zones" })).toContainText("None yet.");
  await expect(page.getByText("Not saved")).toHaveCount(0);

  // Revert is a step of its own: Undo brings the zone back. Saved, then taken out again.
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByRole("region", { name: "Zones" }).getByRole("button")).toHaveCount(1);
  await page.getByRole("button", { name: "Save to mod" }).click();
  await expect(page.getByRole("region", { name: "Save" })).toContainText("Saved [church]");
  await page.getByRole("button", { name: "Remove from mod" }).click();
  const dialog = page.getByRole("dialog", { name: "Remove the profile?" });
  await dialog.getByRole("button", { name: "Remove" }).click();
  await expect(page.getByRole("region", { name: "Save" })).toContainText("Took [church] out of structures.toml.");
  await expect(page.getByRole("region", { name: "Zones" })).toContainText("None yet.");
});

test("an unsaved profile is asked about before leaving the mod", async ({ page }) => {
  await boot(page);
  await openStructures(page);
  await openKey(page, "church");
  await tool(page, "Circle");
  await drag(page, [0.5, 0.5], [0.55, 0.5]);
  await expect(zoneCard(page)).toContainText("Zone 1 of 1");
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Squad Settings/ }).click();
  const dialog = page.getByRole("dialog", { name: "Save your changes?" });
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(zoneCard(page)).toContainText("Zone 1 of 1");
});

test("the Structures view fits the window sizes", async ({ page }) => {
  await boot(page);
  await openStructures(page);
  await openKey(page, "church");
  for (const size of [
    { width: 1024, height: 700 },
    { width: 1280, height: 800 },
    { width: 2000, height: 1088 },
  ]) {
    await page.setViewportSize(size);
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    expect(height).toBe(size.height);
    const c = await canvas(page).boundingBox();
    expect(c && c.width).toBeGreaterThan(size.width / 4);
    expect(c && c.height).toBeGreaterThan(size.height / 4);
    const save = await page.getByRole("button", { name: "Save to mod" }).boundingBox();
    expect(save && save.y + save.height).toBeLessThanOrEqual(size.height);
  }
});

import { expect, test, type Page } from "./fixtures";

async function boot(page: Page, init: Record<string, unknown> = {}) {
  await page.addInitScript((i) => {
    window.__qmMockInit = i as never;
  }, { spriteMods: true, ...init });
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

async function openMod(page: Page, mod: RegExp) {
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: mod }).click();
}

async function openSprites(page: Page, mod: RegExp) {
  await openMod(page, mod);
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Sprites" }).click();
  await expect(page.getByRole("region", { name: "Sprite line-up" })).toBeVisible();
}

/** Picks your sprite in the picker by its tile's name. */
async function pickMine(page: Page, tile: string) {
  await page.getByRole("button", { name: "Pick your sprite" }).click();
  const dialog = page.getByRole("dialog", { name: "Pick your sprite" });
  await dialog.getByRole("button", { name: tile }).click();
  await expect(dialog).toHaveCount(0);
}

const controls = (page: Page) => page.getByRole("region", { name: "Sprite line-up" });
const placeBox = (page: Page) => page.getByRole("region", { name: "Place" });

test("an asset is lined up over the game's image it replaces and saved into qm.toml", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_fire, 64 x 40");
  const c = controls(page);
  await expect(c.getByText("Shown in game as")).toContainText("allied_fire");
  // The game's image is put under it to compare, at half opacity.
  await expect(c.getByRole("region", { name: "Compare with" })).toContainText("60 x 30, the game");
  await expect(page.getByRole("slider", { name: "Opacity of the comparison" })).toHaveValue("50");
  // No place yet: your sprite fills the game's box.
  await expect(placeBox(page).getByRole("spinbutton", { name: "Width" })).toHaveValue("60");
  await expect(page.getByRole("button", { name: "Save to mod" })).toBeDisabled();

  // Arrow keys on the canvas move it; Shift moves ten.
  const canvas = page.getByRole("application", { name: "Line-up canvas" });
  await canvas.focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Shift+ArrowUp");
  await expect(placeBox(page).getByRole("spinbutton", { name: "Move right" })).toHaveValue("1");
  await expect(placeBox(page).getByRole("spinbutton", { name: "Move down" })).toHaveValue("-10");
  // Actual size: the file's own 64 x 40 (drawn at the game's size), its middle kept.
  await page.getByRole("button", { name: "Actual size" }).click();
  await expect(placeBox(page).getByRole("spinbutton", { name: "Width" })).toHaveValue("64");
  await expect(placeBox(page).getByRole("spinbutton", { name: "Height" })).toHaveValue("40");
  await expect(page.getByText("Not saved")).toBeVisible();
  // Undo goes back a step.
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(placeBox(page).getByRole("spinbutton", { name: "Width" })).toHaveValue("60");
  await page.getByRole("button", { name: "Redo" }).click();

  await page.getByRole("button", { name: "Save to mod" }).click();
  const saved = page.getByRole("region", { name: "Save" });
  await expect(saved).toContainText("Saved into qm.toml, [sprites.allied_fire]");
  await expect(saved).toContainText('Added "sprite_transforms" to mod.json');
  await saved.getByText("The lines in qm.toml").click();
  await expect(saved.locator("pre")).toHaveText("[sprites.allied_fire]\noffset = [-1, -15]\ndraw_size = [64, 40]");
  await expect(page.getByText("Not saved")).toHaveCount(0);

  // The Files view shows what was written.
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Files" }).click();
  await page.getByRole("treeitem", { name: "qm.toml" }).click();
  await expect(page.getByRole("textbox", { name: /^Editing qm.toml/ })).toContainText("draw_size = [64, 40]");
});

test("an image clicked in Files opens in the line-up, and a file the game does not load says so", async ({ page }) => {
  await boot(page);
  await openMod(page, /New Uniforms/);
  await page.getByRole("treeitem", { name: "idea.png" }).click();
  await expect(page.getByRole("region", { name: "Sprite line-up" })).toBeVisible();
  await expect(controls(page).getByRole("region", { name: "Your sprite" })).toContainText("idea");
  await expect(controls(page)).toContainText("The game does not load this file");
  await expect(page.getByText("so its place cannot be saved")).toBeVisible();
});

test("compares with another image and steps through its set", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_walk1, 64 x 40");
  const compare = controls(page).getByRole("region", { name: "Compare with" });
  await compare.getByRole("button", { name: "Pick another" }).click();
  const dialog = page.getByRole("dialog", { name: "Pick an image to compare with" });
  await expect(dialog.getByRole("button", { name: "The game" })).toHaveAttribute("aria-pressed", "true");
  await dialog.getByRole("textbox", { name: "Find an image" }).fill("walk");
  await expect(dialog.getByRole("list", { name: "Images" }).getByRole("button")).toHaveCount(3);
  await dialog.getByRole("button", { name: "allied_walk2, 60 x 30" }).click();
  await expect(compare).toContainText("allied_walk2");
  await expect(compare).toContainText("2 of 3");
  await compare.getByRole("button", { name: "Next in the set" }).click();
  await expect(compare).toContainText("allied_walk3");
  // Your own set steps too.
  const mine = controls(page).getByRole("region", { name: "Your sprite" });
  await expect(mine).toContainText("1 of 2");
  await mine.getByRole("button", { name: "Next in the set" }).click();
  await expect(mine).toContainText("allied_walk2");
});

test("a faction's frame is saved into its [sprites] entry", async ({ page }) => {
  await boot(page);
  await openSprites(page, /Red Army/);
  await pickMine(page, "fire, 70 x 35");
  await expect(page.getByRole("region", { name: "Save" })).toContainText("Into faction.toml");
  const turn = placeBox(page).getByRole("spinbutton", { name: "Turn in degrees" });
  await turn.fill("-12");
  await turn.press("Enter");
  await placeBox(page).getByRole("button", { name: "Left-right" }).click();
  await page.getByRole("button", { name: "Save to mod" }).click();
  const saved = page.getByRole("region", { name: "Save" });
  await saved.getByText("The lines in faction.toml").click();
  await expect(saved.locator("pre")).toHaveText('[sprites]\nallied_fire = { rotate = -12, flip = "x" }');
});

test("an unsaved place is asked about before leaving the mod", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_fire, 64 x 40");
  await page.getByRole("button", { name: "Reset" }).click();
  await placeBox(page).getByRole("button", { name: "Up-down" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Field Radio/ }).click();
  const dialog = page.getByRole("dialog", { name: "Save your changes?" });
  await expect(dialog).toContainText("The place of allied_fire");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  // Picking another image of the same mod asks too.
  await page.getByRole("region", { name: "Your sprite" }).getByRole("button", { name: "Pick another" }).click();
  await page.getByRole("dialog", { name: "Pick your sprite" }).getByRole("button", { name: "allied_walk1, 64 x 40" }).click();
  const ask = page.getByRole("dialog", { name: "Save the place first?" });
  await expect(ask).toBeVisible();
  await ask.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("region", { name: "Your sprite" })).toContainText("allied_walk1");
});

test("the line-up fits both window sizes", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_fire, 64 x 40");
  for (const size of [
    { width: 1280, height: 800 },
    { width: 2000, height: 1088 },
  ]) {
    await page.setViewportSize(size);
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    expect(height).toBe(size.height);
    const canvas = await page.getByRole("application", { name: "Line-up canvas" }).boundingBox();
    expect(canvas && canvas.width).toBeGreaterThan(size.width / 3);
    expect(canvas && canvas.height).toBeGreaterThan(size.height / 2);
    const save = await page.getByRole("button", { name: "Save to mod" }).boundingBox();
    expect(save).not.toBeNull();
  }
});

test("Match the drawing, the file's scale, Revert and the game's image again", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_fire, 64 x 40");
  const width = placeBox(page).getByRole("spinbutton", { name: "Width" });
  // Your drawn part is sized and moved over the game's.
  await page.getByRole("button", { name: "Match the drawing" }).click();
  await expect(width).not.toHaveValue("60");
  await expect(page.getByText("Not saved")).toBeVisible();
  // Revert goes back to the place saved in the mod (none: the whole box).
  await page.getByRole("button", { name: "Revert" }).click();
  await expect(width).toHaveValue("60");
  await expect(page.getByText("Not saved")).toHaveCount(0);
  // A file drawn at twice the game's size: Actual size halves it.
  await page.getByRole("combobox", { name: "Drawn at" }).click();
  await page.getByRole("option", { name: "2x the game's size" }).click();
  await page.getByRole("button", { name: "Actual size" }).click();
  await expect(width).toHaveValue("32");
  await expect(placeBox(page).getByRole("spinbutton", { name: "Height" })).toHaveValue("20");
  // Another comparison, then back to the game's image.
  const compare = controls(page).getByRole("region", { name: "Compare with" });
  await compare.getByRole("button", { name: "Pick another" }).click();
  const dialog = page.getByRole("dialog", { name: "Pick an image to compare with" });
  await dialog.getByRole("button", { name: "top_m1, 40 x 12" }).click();
  await expect(compare).toContainText("top_m1");
  await compare.getByRole("button", { name: "The game's image" }).click();
  await expect(compare).toContainText("allied_fire");
  await expect(compare.getByRole("button", { name: "The game's image" })).toHaveCount(0);
});

test("the picker searches every other mod at once", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_fire, 64 x 40");
  await controls(page).getByRole("region", { name: "Compare with" }).getByRole("button", { name: "Pick another" }).click();
  const dialog = page.getByRole("dialog", { name: "Pick an image to compare with" });
  // Comparing allied_fire: the game's allied_fire comes first.
  await expect(dialog.getByRole("list", { name: "Images" }).getByRole("button").first()).toHaveAccessibleName("allied_fire, 60 x 30");
  await dialog.getByRole("button", { name: "Other mods" }).click();
  await expect(dialog.getByRole("button", { name: "fire, 70 x 35" })).toContainText("Red Army");
  await dialog.getByRole("textbox", { name: "Find an image" }).fill("red army");
  await expect(dialog.getByRole("list", { name: "Images" }).getByRole("button")).toHaveCount(1);
});

test("a place is not saved over edits to the same file in Files", async ({ page }) => {
  await boot(page);
  await openMod(page, /Red Army/);
  await page.getByRole("treeitem", { name: "faction.toml" }).click();
  const editor = page.getByRole("textbox", { name: /^Editing faction.toml/ });
  await editor.click();
  await page.keyboard.press("Control+End");
  await page.keyboard.type("# a note");
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Sprites" }).click();
  await pickMine(page, "fire, 70 x 35");
  await placeBox(page).getByRole("button", { name: "Left-right" }).click();
  const bar = page.getByRole("region", { name: "Save" });
  await expect(bar).toContainText("faction.toml has changes not saved in the Files view");
  await expect(page.getByRole("button", { name: "Save to mod" })).toBeDisabled();
  await bar.getByRole("button", { name: "Open it" }).click();
  await expect(page.getByRole("tab", { name: /faction.toml/ })).toHaveAttribute("aria-selected", "true");
});

test("the debris maker cuts pieces sized like a vehicle's debris and saves them into the mod", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_fire, 64 x 40");
  await page.getByRole("button", { name: "Make debris" }).click();
  const dialog = page.getByRole("dialog", { name: "Make debris" });
  const pieces = dialog.getByRole("list", { name: "The pieces" }).getByRole("listitem");
  await expect(pieces).toHaveCount(13);
  await dialog.getByRole("spinbutton", { name: "How many pieces" }).fill("5");
  await expect(pieces).toHaveCount(5);
  // Burnt and inked as the game's debris, unless turned off.
  const burnt = dialog.getByRole("checkbox", { name: "Burnt" });
  await expect(burnt).toBeChecked();
  const finished = await pieces.first().getAttribute("src");
  await burnt.uncheck();
  await dialog.getByRole("combobox", { name: "Ink" }).click();
  await page.getByRole("option", { name: "None" }).click();
  await expect(pieces.first()).not.toHaveAttribute("src", finished ?? "");
  const clean = await pieces.first().getAttribute("src");
  await burnt.check();
  await expect(pieces.first()).not.toHaveAttribute("src", clean ?? "");
  await dialog.getByRole("textbox", { name: "File name before the number" }).fill("vehicles/late/debris");
  await dialog.getByRole("button", { name: "Save 5 pieces" }).click();
  await expect(dialog.getByRole("status")).toContainText('debris = "vehicles/late/debris"');
  await dialog.getByRole("button", { name: "Done" }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Files" }).click();
  await expect(page.getByRole("treeitem", { name: "debris5.png" })).toBeVisible();
});

test("the wreck maker draws a wreck the size of a vehicle's and saves it into the mod", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await pickMine(page, "allied_fire, 64 x 40");
  await page.getByRole("button", { name: "Make wreck" }).click();
  const dialog = page.getByRole("dialog", { name: "Make wreck" });
  const wreck = dialog.getByRole("img", { name: "Wreck of the sherman" });
  await expect(wreck).toBeVisible();
  await expect(dialog.getByRole("note")).toContainText("The game's wreck is 210 x 410.");
  // The game's turret by default; on the hull, blown off, gone: each draws another wreck.
  await expect(dialog.getByRole("combobox", { name: "Turret" })).toContainText("The game's turret");
  const first = await wreck.getAttribute("src");
  await dialog.getByRole("button", { name: "Blown off" }).click();
  await expect(wreck).not.toHaveAttribute("src", first ?? "");
  const off = await wreck.getAttribute("src");
  await dialog.getByRole("button", { name: "Again" }).click();
  await expect(wreck).not.toHaveAttribute("src", off ?? "");
  // A vehicle that leaves another's wreck: told so.
  await dialog.getByRole("combobox", { name: "Wreck of" }).click();
  await page.getByRole("option", { name: "m20" }).click();
  await expect(dialog.getByRole("note")).toContainText("it leaves greyHound_husk for this vehicle; your wreck is shown in its place");
  await expect(dialog.getByRole("img", { name: "Wreck of the m20" })).toBeVisible();
  await dialog.getByRole("textbox", { name: "Wreck file" }).fill("vehicles/m20/wreck.png");
  await dialog.getByRole("button", { name: "Save wreck" }).click();
  await expect(dialog.getByRole("status")).toContainText('[vehicles.m20] wreck = "vehicles/m20/wreck.png"');
  await dialog.getByRole("button", { name: "Done" }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Files" }).click();
  await expect(page.getByRole("treeitem", { name: "wreck.png" })).toBeVisible();
});

test("a new image under assets/ is offered a folder of its own, not the game's file names", async ({ page }) => {
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await page.evaluate(() => window.__qmMockEngineWrite!("NewUniforms", "assets/sprites/shermanLateBody.png", "PNG 64x40"));
  await pickMine(page, "shermanLateBody, 64 x 40");
  await page.getByRole("button", { name: "Make debris" }).click();
  await expect(page.getByRole("textbox", { name: "File name before the number" })).toHaveValue("vehicles/sherman/debris");
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Make wreck" }).click();
  await expect(page.getByRole("textbox", { name: "Wreck file" })).toHaveValue("vehicles/sherman/wreck.png");
});

test("the crater maker draws a crater the game's size and saves it in place of the game's", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await boot(page);
  await openSprites(page, /New Uniforms/);
  await page.getByRole("button", { name: "Make crater" }).click();
  const dialog = page.getByRole("dialog", { name: "Make crater" });
  const crater = dialog.getByRole("img", { name: "Your crater" });
  await expect(crater).toBeVisible();
  await expect(dialog.getByRole("note")).toContainText("The game's crater, left by explosions outside a roofed building, drawn larger for a bigger blast, is 201 x 192.");
  const first = await crater.getAttribute("src");
  await dialog.getByRole("button", { name: "Again" }).click();
  await expect(crater).not.toHaveAttribute("src", first ?? "");
  await expect(dialog.getByRole("textbox", { name: "Crater file" })).toHaveValue("assets/sprites/crater.png");
  // Another crater: its own file name.
  await dialog.getByRole("combobox", { name: "Crater" }).click();
  await page.getByRole("option", { name: "deepCrater" }).click();
  await expect(dialog.getByRole("textbox", { name: "Crater file" })).toHaveValue("assets/sprites/deepCrater.png");
  await dialog.getByRole("button", { name: "Save crater" }).click();
  await expect(dialog.getByRole("status")).toContainText("It replaces the game's deepCrater while the mod is on");
  await dialog.getByRole("button", { name: "Done" }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Files" }).click();
  await expect(page.getByRole("treeitem", { name: "deepCrater.png" })).toBeVisible();
});

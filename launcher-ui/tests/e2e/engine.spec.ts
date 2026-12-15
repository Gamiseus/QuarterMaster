import { expect, test, type Page } from "./fixtures";

async function boot(page: Page, init: Record<string, unknown> = {}) {
  await page.addInitScript((i) => {
    window.__qmMockInit = i as never;
  }, init);
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
}

async function openEngine(page: Page) {
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Mod Engine" })).toBeVisible();
}

async function openFieldRadio(page: Page) {
  await openEngine(page);
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Field Radio/ }).click();
  await expect(page.getByRole("tab", { name: "qm.toml" })).toHaveAttribute("aria-selected", "true");
}

function editor(page: Page) {
  return page.getByRole("textbox", { name: /^Editing / });
}

/** Types at the end of the open file. */
async function typeAtEnd(page: Page, text: string) {
  await editor(page).click();
  await page.keyboard.press("Control+End");
  await page.keyboard.type(text);
}

const problems = (page: Page) => page.getByRole("region", { name: "Problems" });

test("opens a workspace mod, lists its files and opens qm.toml first", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  const tree = page.getByRole("tree", { name: "Files of the mod" });
  await expect(tree.getByRole("treeitem")).toHaveText(["assets", "includes", "radio.lua", "mod.json", "qm.toml", "README.md"]);
  await expect(editor(page)).toContainText('id = "field_radio:call"');
  await expect(problems(page)).toContainText("None");
});

test("a typing mistake shows as a problem and clears when fixed; saving runs the full check", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  await typeAtEnd(page, "broken line");
  await expect(page.getByRole("tab", { name: /qm\.toml/ })).toContainText("*");
  const row = problems(page).getByRole("button", { name: /Expected `key = value` on this line/ });
  await expect(row).toBeVisible();
  await expect(row).toContainText("qm.toml:28");
  await expect(page.locator(".cm-lintRange-error")).toHaveCount(1);

  await page.keyboard.press("Shift+Home");
  await page.keyboard.press("Backspace");
  await expect(row).toHaveCount(0);
  await page.keyboard.press("Control+s");
  await expect(page.getByRole("tab", { name: /qm\.toml/ })).not.toContainText("*");
  await expect(problems(page)).toContainText("Last full check: 2 patches, 2 found their place in the game.");
  await expect(page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Field Radio/ })).toContainText("Checked");
});

test("a problem in another file opens that file at the line", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  await page.getByRole("treeitem", { name: "radio.lua" }).click();
  // An extra closing bracket (an opening one gets its pair typed for you).
  await typeAtEnd(page, "x = 1)");
  await page.getByRole("button", { name: "Save all" }).click();
  await page.getByRole("tab", { name: "qm.toml" }).click();
  const row = problems(page).getByRole("button", { name: /'\)' expected/ });
  await expect(row).toContainText("includes/radio.lua:9");
  await row.click();
  await expect(page.getByRole("tab", { name: "radio.lua" })).toHaveAttribute("aria-selected", "true");
});

test("a file changed on disk reloads when clean, and asks when it has edits", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  await page.evaluate(() => window.__qmMockEngineWrite?.("FieldRadio", "qm.toml", '[manifest]\nversion = "0.3.0"\n'));
  await expect(editor(page)).toContainText('version = "0.3.0"');
  await expect(editor(page)).not.toContainText("field_radio:call");

  await typeAtEnd(page, "\n# mine");
  await page.evaluate(() => window.__qmMockEngineWrite?.("FieldRadio", "qm.toml", '[manifest]\nversion = "0.4.0"\n'));
  const callout = page.getByRole("note").filter({ hasText: "Changed on disk" });
  await expect(callout).toBeVisible();
  await expect(editor(page)).toContainText("# mine");
  await callout.getByRole("button", { name: "Keep mine" }).click();
  await expect(callout).toHaveCount(0);
  await expect(page.getByRole("tab", { name: /qm\.toml/ })).not.toContainText("*");

  // Saving over a newer file without the callout is refused, then Reload takes the disk's text.
  await typeAtEnd(page, "\n# again");
  await page.evaluate(() => window.__qmMockEngineWrite?.("FieldRadio", "qm.toml", '[manifest]\nversion = "0.5.0"\n'));
  await expect(callout).toBeVisible();
  await page.keyboard.press("Control+s");
  await expect(page.getByText("qm.toml changed on disk since you opened it.")).toBeVisible();
  await callout.getByRole("button", { name: "Reload" }).click();
  await expect(editor(page)).toContainText('version = "0.5.0"');
  await expect(editor(page)).not.toContainText("# again");
});

test("unsaved edits are asked about before leaving; Cancel stays, Save all saves and leaves", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  await typeAtEnd(page, "\n# note");
  const nav = page.getByRole("navigation", { name: "Main" });
  await nav.getByRole("button", { name: "Saves", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Save your changes?" });
  await expect(dialog).toContainText("qm.toml has changes that are not saved.");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Mod Engine" })).toBeVisible();

  // Another mod in the list asks too.
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Squad Settings/ }).click();
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Cancel" }).click();

  await nav.getByRole("button", { name: "Saves", exact: true }).click();
  await dialog.getByRole("button", { name: "Save all" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Saves" })).toBeVisible();
  await openEngine(page);
  await expect(editor(page)).toContainText("# note");
  await expect(page.getByRole("tab", { name: /qm\.toml/ })).not.toContainText("*");
});

test("Don't save drops the edits", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  await typeAtEnd(page, "\n# lost");
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Mods", exact: true }).click();
  await page.getByRole("dialog", { name: "Save your changes?" }).getByRole("button", { name: "Don't save" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Mods" })).toBeVisible();
  await openEngine(page);
  await expect(editor(page)).not.toContainText("# lost");
});

test("new file, rename and move to the Recycle Bin", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  await page.getByRole("treeitem", { name: "includes" }).click();
  await page.getByRole("button", { name: "New file" }).click();
  const create = page.getByRole("dialog", { name: "New file" });
  await expect(create).toContainText("In includes/.");
  await create.getByRole("textbox", { name: "File name" }).fill("hud.lua");
  await create.getByRole("button", { name: "Create" }).click();
  await expect(page.getByRole("tab", { name: "hud.lua" })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("treeitem", { name: "hud.lua" })).toBeVisible();

  // A taken name is refused and the dialog stays open. A file's row stands for its folder.
  await page.getByRole("treeitem", { name: "radio.lua" }).click();
  await page.getByRole("button", { name: "New file" }).click();
  await create.getByRole("textbox", { name: "File name" }).fill("radio.lua");
  await create.getByRole("button", { name: "Create" }).click();
  await expect(page.getByText("'includes/radio.lua' already exists.")).toBeVisible();
  await create.getByRole("button", { name: "Cancel" }).click();

  await page.getByRole("treeitem", { name: "hud.lua" }).click();
  await page.getByRole("button", { name: "Rename" }).click();
  const rename = page.getByRole("dialog", { name: "Rename" });
  await expect(rename.getByRole("textbox", { name: "New name" })).toHaveValue("hud.lua");
  await rename.getByRole("textbox", { name: "New name" }).fill("compass.lua");
  await rename.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("tab", { name: "compass.lua" })).toBeVisible();
  await expect(page.getByRole("treeitem", { name: "hud.lua" })).toHaveCount(0);

  await page.getByRole("button", { name: "Move to the Recycle Bin" }).click();
  const confirm = page.getByRole("dialog", { name: "Move to the Recycle Bin?" });
  await expect(confirm).toContainText("includes/compass.lua goes to the Recycle Bin.");
  await confirm.getByRole("button", { name: "Move to the Recycle Bin" }).click();
  await expect(page.getByRole("treeitem", { name: "compass.lua" })).toHaveCount(0);
  await expect(page.getByRole("tab", { name: "compass.lua" })).toHaveCount(0);
});

test("library mods are read-only and can be copied to the workspace", async ({ page }) => {
  await boot(page);
  await openEngine(page);
  await page.getByRole("button", { name: "Library 6, read-only" }).click();
  await page.getByRole("list", { name: "Installed library mods" }).getByRole("button", { name: /^GMenu/ }).click();
  await expect(page.getByRole("note").filter({ hasText: "Read-only" })).toContainText("Copy GMenu to the workspace to change it.");
  await expect(page.getByRole("textbox", { name: /^Viewing / })).toHaveAttribute("contenteditable", "false");
  await expect(page.getByRole("button", { name: "New file" })).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Problems" })).toHaveCount(0);

  await page.getByRole("button", { name: "Copy GMenu to the workspace" }).click();
  await expect(page.getByText("Copied GMenu into the workspace as GMenu. Edits go to the copy.")).toBeVisible();
  const workspace = page.getByRole("navigation", { name: "Mods in the workspace" });
  await expect(workspace.getByRole("button", { name: /^GMenu/ }).first()).toHaveAttribute("aria-current", "true");
  await expect(editor(page)).toContainText('id = "gmenu:main"');
});

test("Open in Mod Engine on a mod's overview shows it read-only", async ({ page }) => {
  await boot(page);
  await page.getByRole("row", { name: "Tactical HUD" }).click();
  await page.getByRole("button", { name: "Open in Mod Engine" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Mod Engine" })).toBeVisible();
  await expect(page.getByRole("note").filter({ hasText: "Read-only" })).toContainText("Tactical HUD");
});

test("without a workspace folder the Mod Engine points to Settings", async ({ page }) => {
  await boot(page, { noWorkspace: true });
  await openEngine(page);
  await expect(page.getByText("Set a workspace mods folder")).toBeVisible();
  await page.getByRole("button", { name: "Open Settings" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
});

test("Lua is not checked when the game's Lua is missing, and the panel says so", async ({ page }) => {
  await boot(page, { engineNoLua: true });
  await openFieldRadio(page);
  await page.getByRole("treeitem", { name: "radio.lua" }).click();
  await expect(problems(page)).toContainText("Lua is checked with the game's own Lua, which was not found.");
});

test("both window sizes keep the three columns usable", async ({ page }) => {
  await boot(page);
  await openFieldRadio(page);
  for (const size of [
    { width: 1280, height: 800 },
    { width: 2000, height: 1088 },
  ]) {
    await page.setViewportSize(size);
    await expect(editor(page)).toBeVisible();
    const box = await editor(page).boundingBox();
    expect(box && box.width).toBeGreaterThan(500);
    await expect(page.getByRole("treeitem", { name: "qm.toml" })).toBeVisible();
  }
});

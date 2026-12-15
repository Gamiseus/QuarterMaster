import { expect, test, type Page } from "./fixtures";

async function boot(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  // The mock's "update ready" toast sits where the dialog's buttons are; close it first.
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Mod Engine" })).toBeVisible();
}

const workspace = (page: Page) => page.getByRole("navigation", { name: "Mods in the workspace" });
const editor = (page: Page) => page.getByRole("textbox", { name: /^Editing / });

async function pick(dialog: ReturnType<Page["getByRole"]>, name: string) {
  await dialog.getByRole("textbox", { name: "Search the templates" }).fill(name);
  await dialog.getByRole("button", { name: new RegExp(`^${name}`) }).click();
  await expect(dialog.getByRole("heading", { level: 3, name })).toBeVisible();
}

test("a new mod from a template opens at the template's first file, with its own names", async ({ page }) => {
  await boot(page);
  await workspace(page).getByRole("button", { name: "New mod" }).click();
  const dialog = page.getByRole("dialog", { name: "New mod from a template" });
  // The catalog follows the wiki's groups of pages, and opens on the first template.
  await expect(dialog.getByRole("list", { name: "Getting started" })).toBeVisible();
  await expect(dialog.getByRole("heading", { level: 3, name: "Empty mod" })).toBeVisible();

  await pick(dialog, "A keybind");
  const files = dialog.getByRole("group", { name: "Files of the template" });
  await expect(files.getByRole("button", { name: "config.toml" })).toHaveAttribute("aria-pressed", "true");
  await expect(dialog.getByLabel("config.toml, as the template has it")).toContainText('id = "example_mod_ping"');
  await files.getByRole("button", { name: "keybind.lua" }).click();
  await expect(dialog.getByLabel("keybind.lua, as the template has it")).toContainText("ExampleMod.onPing");

  await dialog.getByRole("button", { name: "Read it" }).click();
  await expect.poll(() => page.evaluate(() => window.__qmMockLog?.openedUrls ?? [])).toContain("https://gamiseus.github.io/wiki/settings-keybinds-and-menus/#keybinds");

  await dialog.getByRole("textbox", { name: "Mod name" }).fill("Field Kit");
  await expect(dialog.getByRole("textbox", { name: "Mod id" })).toHaveValue("field_kit");
  await expect(dialog).toContainText("The mod goes in the workspace folder FieldKit.");
  await dialog.getByRole("button", { name: "Create mod" }).click();

  await expect(dialog).toHaveCount(0);
  await expect(page.getByText('Made Field Kit from the template "A keybind", in the workspace folder FieldKit.')).toBeVisible();
  await expect(workspace(page).getByRole("button", { name: /^Field Kit/ })).toHaveAttribute("aria-current", "true");
  await expect(page.getByRole("tab", { name: "config.toml" })).toHaveAttribute("aria-selected", "true");
  // Only the template's first file opens.
  await expect(page.getByRole("tab", { name: "qm.toml" })).toHaveCount(0);
  await expect(editor(page)).toContainText('id = "field_kit_ping"');
  await expect(editor(page)).toContainText('on_trigger = "FieldKit.onPing"');
  await expect(page.getByRole("tree", { name: "Files of the mod" }).getByRole("treeitem")).toHaveText(["config.toml", "keybind.lua", "mod.json", "qm.toml", "README.md"]);
});

test("a taken folder or a bad id keeps Create off", async ({ page }) => {
  await boot(page);
  await workspace(page).getByRole("button", { name: "New mod" }).click();
  const dialog = page.getByRole("dialog", { name: "New mod from a template" });
  const create = dialog.getByRole("button", { name: "Create mod" });
  await expect(create).toBeDisabled();

  await dialog.getByRole("textbox", { name: "Mod name" }).fill("Field Radio");
  await expect(dialog).toContainText("The workspace already has a folder named FieldRadio.");
  await expect(create).toBeDisabled();

  await dialog.getByRole("textbox", { name: "Mod name" }).fill("Field Radio 2");
  await dialog.getByRole("textbox", { name: "Mod id" }).fill("2radio");
  await expect(dialog).toContainText("An id starts with a lower-case letter");
  await expect(create).toBeDisabled();
  // An id typed by hand stays when the name changes.
  await dialog.getByRole("textbox", { name: "Mod id" }).fill("radio_two");
  await dialog.getByRole("textbox", { name: "Mod name" }).fill("Radio Two");
  await expect(dialog.getByRole("textbox", { name: "Mod id" })).toHaveValue("radio_two");
  await expect(create).toBeEnabled();

  await dialog.getByRole("textbox", { name: "Search the templates" }).fill("nothing like this");
  await expect(dialog).toContainText('No template matches "nothing like this".');
});

test("an example joins the open mod; the same one again is refused", async ({ page }) => {
  await boot(page);
  await workspace(page).getByRole("button", { name: /Field Radio/ }).click();
  await expect(page.getByRole("tab", { name: "qm.toml" })).toHaveAttribute("aria-selected", "true");
  await page.getByRole("button", { name: "Add example" }).click();
  const dialog = page.getByRole("dialog", { name: "Add an example to Field Radio" });
  // A whole-mod template is not offered.
  await expect(dialog.getByRole("button", { name: /^Empty mod/ })).toHaveCount(0);

  await pick(dialog, "A keybind");
  const changes = dialog.getByRole("list", { name: "What adding it changes" });
  await expect(changes.getByRole("listitem")).toHaveText([/New\s*config\.toml\s*a new file/, /New\s*keybind\.lua\s*a new file/, /Added to\s*qm\.toml\s*adds field_radio:keybind_module/]);
  await dialog.getByRole("button", { name: "Add to Field Radio" }).click();

  await expect(dialog).toHaveCount(0);
  await expect(page.getByText('Added the example "A keybind": 3 files changed.')).toBeVisible();
  await expect(page.getByRole("tab", { name: "config.toml" })).toHaveAttribute("aria-selected", "true");
  await expect(editor(page)).toContainText('id = "field_radio_ping"');
  await expect(page.getByRole("treeitem", { name: "keybind.lua" })).toBeVisible();
  // The mod's open qm.toml shows what is on disk now.
  await page.getByRole("tab", { name: "qm.toml" }).click();
  await expect(editor(page)).toContainText('# Added from the template "A keybind".');
  await expect(editor(page)).toContainText('id = "field_radio:call"');

  await page.getByRole("button", { name: "Add example" }).click();
  await pick(dialog, "A keybind");
  await expect(dialog.getByRole("note")).toContainText("This example cannot be added to Field Radio");
  await expect(dialog.getByRole("note")).toContainText("config.toml already has field_radio_ping.");
  await expect(dialog.getByRole("button", { name: "Add to Field Radio" })).toBeDisabled();
});

test("unsaved edits are settled before the template dialog opens", async ({ page }) => {
  await boot(page);
  await workspace(page).getByRole("button", { name: /Field Radio/ }).click();
  await editor(page).click();
  await page.keyboard.press("Control+End");
  await page.keyboard.type("\n# unsaved");

  const dialog = page.getByRole("dialog", { name: "New mod from a template" });
  const unsaved = page.getByRole("dialog", { name: "Save your changes?" });
  await workspace(page).getByRole("button", { name: "New mod" }).click();
  await unsaved.getByRole("button", { name: "Cancel" }).click();
  // Nothing opens and the edits stay.
  await expect(dialog).toHaveCount(0);
  await expect(editor(page)).toContainText("# unsaved");

  await workspace(page).getByRole("button", { name: "New mod" }).click();
  await unsaved.getByRole("button", { name: "Save all" }).click();
  await expect(dialog).toBeVisible();
  await dialog.getByRole("textbox", { name: "Mod name" }).fill("Field Kit");
  await dialog.getByRole("button", { name: "Create mod" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(workspace(page).getByRole("button", { name: /^Field Kit/ })).toHaveAttribute("aria-current", "true");
});

import { expect, test, type Page } from "./fixtures";

type Log = NonNullable<Window["__qmMockLog"]>;
const mockLog = async (page: Page): Promise<Log> => {
  await page.waitForFunction(() => window.__qmMockLog !== undefined);
  return page.evaluate(() => structuredClone(window.__qmMockLog!));
};

async function drop(page: Page, paths: string[]) {
  await page.waitForFunction(() => typeof window.__qmMockDrop === "function");
  await page.evaluate((p) => window.__qmMockDrop!(p), paths);
}

test("the trash button on a row asks, then uninstalls that mod", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("row", { name: "Better Medics" }).getByRole("button", { name: "Uninstall Better Medics" }).click();
  const confirm = page.getByRole("dialog", { name: "Uninstall Better Medics?" });
  await confirm.getByRole("button", { name: "Uninstall" }).click();
  await expect(confirm).toBeHidden();
  await expect(page.getByRole("row", { name: "Better Medics" })).toHaveCount(0);
  expect((await mockLog(page)).uninstalls).toEqual(["better-medics"]);
});

test("Select all and Uninstall removes every mod after one confirmation", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await expect(page.getByRole("toolbar", { name: "Selected mods" })).toHaveCount(0);
  await page.getByRole("button", { name: "Select all" }).click();
  const bar = page.getByRole("toolbar", { name: "Selected mods" });
  await expect(bar).toContainText("6 mods selected");
  await bar.getByRole("button", { name: "Uninstall..." }).click();
  const confirm = page.getByRole("dialog", { name: "Uninstall 6 mods?" });
  await expect(confirm.getByRole("list", { name: "Mods to uninstall" }).getByRole("listitem")).toHaveCount(6);
  await confirm.getByRole("button", { name: "Uninstall" }).click();
  await expect(confirm).toBeHidden();
  await expect(page.getByText("No mods installed")).toBeVisible();
  expect((await mockLog(page)).uninstalls).toHaveLength(6);
});

test("dropping several archives and folders lists and installs the mods of each", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await drop(page, ["C:/Mods/pack.zip", "C:/Mods/Night Ops.zip", "C:/Mods/badid.zip", "C:/Mods/Trench Tools"]);

  const dialog = page.getByRole("dialog", { name: "Add mod" });
  await expect(dialog.getByText("C:/Mods/pack.zip", { exact: true })).toBeVisible();
  await expect(dialog.getByText("C:/Mods/Trench Tools", { exact: true })).toBeVisible();
  await expect(dialog.getByRole("checkbox")).toHaveCount(4);
  await expect(dialog.getByRole("checkbox", { name: "Night Ops 1.0.0" })).toBeChecked();
  // One that cannot be read does not stop the others.
  await expect(dialog.getByText("This archive cannot be installed")).toHaveCount(1);
  await dialog.getByRole("checkbox", { name: "GMenu 1.3.0" }).uncheck();
  await dialog.getByRole("button", { name: "Install" }).click();
  await expect(dialog).toBeHidden();

  for (const name of ["Field Radio", "Night Ops", "Trench Tools"]) {
    await expect(page.getByRole("row", { name })).toBeVisible();
  }
  const log = await mockLog(page);
  expect(log.imports.map((r) => r.path)).toEqual(["C:/Mods/pack.zip", "C:/Mods/Night Ops.zip", "C:/Mods/Trench Tools"]);
  expect(log.imports[0].selected_mod_ids).toEqual(["field-radio"]);
});

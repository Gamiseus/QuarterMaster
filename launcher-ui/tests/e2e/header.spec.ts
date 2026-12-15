// The screen header in a small window: the title stays whole and the actions go on a line of
// their own, each label on one line.
import { expect, test } from "./fixtures";

test("in a small window the Mod Engine header keeps its title and view names whole", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 });
  await page.goto("/");
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Field Radio/ }).click();
  const title = page.getByRole("heading", { level: 1, name: "Mod Engine" });
  // The lines its text is laid out on.
  const lines = (l: import("@playwright/test").Locator) =>
    l.evaluate((el) => {
      const r = document.createRange();
      r.selectNodeContents(el);
      return new Set([...r.getClientRects()].map((c) => Math.round(c.top))).size;
    });
  expect(await lines(title)).toBe(1);
  for (const b of await page.getByRole("group", { name: "View" }).getByRole("button").all()) expect(await lines(b)).toBe(1);
});

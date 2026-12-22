// The Maps view's area tool: an area drawn, moved and sized on the map, made a circle, given a
// zone and removed; one put down from the keyboard; a group's box sized by its handles.
import { expect, test, type Page } from "./fixtures";

async function openMap(page: Page) {
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /Field Radio/ }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Maps" }).click();
  const ed = page.getByRole("region", { name: "Editing the map type old_city" });
  await expect(page.getByRole("img", { name: /old city \(this mod\), seed 1/ })).toBeVisible();
  const view = page.getByRole("group", { name: /^The map: the arrow keys/ });
  const box = (await view.boundingBox())!;
  // At fit height the whole height shows: screen pixels to a game pixel.
  const k = (await view.evaluate((el) => el.clientHeight)) / 720;
  const at = (x: number, y: number) => [box.x + x * k, box.y + y * k] as const;
  const drag = async (from: [number, number], to: [number, number]) => {
    await page.mouse.move(...at(...from));
    await page.mouse.down();
    await page.mouse.move(...at((from[0] + to[0]) / 2, (from[1] + to[1]) / 2));
    await page.mouse.move(...at(...to));
    await page.mouse.up();
  };
  const field = (name: string) => ed.getByRole("spinbutton", { name, exact: true });
  const near = async (name: string, want: number) => expect.poll(async () => Math.abs(Number(await field(name).inputValue()) - want)).toBeLessThan(6);
  return { ed, view, at, drag, field, near };
}

test("an area is drawn on the map, moved, sized, made a circle and removed", async ({ page }) => {
  const { ed, drag, near, field } = await openMap(page);
  await ed.getByRole("button", { name: "Add more" }).click();
  await page.getByRole("menuitem", { name: /^Area/ }).click();
  await expect(page.getByText("Drag on the map to draw the area", { exact: false })).toBeVisible();
  await drag([400, 200], [700, 420]);
  await expect(ed.getByRole("heading", { name: "Area area_1" })).toBeVisible();
  await expect(page.getByText("Drag on the map to draw the area", { exact: false })).toHaveCount(0);
  await near("From", 400);
  await near("To", 700);
  await near("Top", 200);
  await near("Bottom", 420);
  // By its middle: moved; by its right side: wider, the rest as it was.
  await drag([500, 260], [600, 310]);
  await near("From", 500);
  await near("Bottom", 470);
  await drag([800, 360], [900, 400]);
  await near("To", 900);
  await near("From", 500);
  await near("Top", 250);
  await page.screenshot({ path: "test-results/map-areas-box.png" });
  // One drag, one step back.
  await ed.getByRole("button", { name: "Undo" }).click();
  await near("To", 800);
  // A circle about the same place.
  await ed.getByRole("radio", { name: "Circle" }).check();
  await near("X", 650);
  await near("Radius", 110);
  await expect(field("From")).toHaveCount(0);
  await drag([760, 360], [800, 360]);
  await near("Radius", 150);
  // What it starts with the battle shows in the outline.
  await ed.getByRole("searchbox", { name: "Find a setting" }).fill("take");
  await ed.getByRole("spinbutton", { name: /Zone take/i }).fill("20");
  await page.keyboard.press("Tab");
  await ed.getByRole("searchbox", { name: "Find a setting" }).fill("");
  const row = ed.getByRole("list", { name: "Groups" }).getByRole("button", { name: /Area area_1/ });
  await expect(row).toContainText("zone");
  await page.screenshot({ path: "test-results/map-areas-circle.png" });
  await ed.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(row).toHaveCount(0);
});

test("an area comes from the keyboard, and Esc leaves drawing", async ({ page }) => {
  const { ed, view } = await openMap(page);
  const area = async () => {
    await ed.getByRole("button", { name: "Add more" }).click();
    await page.getByRole("menuitem", { name: /^Area/ }).click();
    await expect(view).toBeFocused();
  };
  await area();
  await page.keyboard.press("Escape");
  await expect(ed.getByRole("list", { name: "Groups" }).getByRole("button", { name: /Area area_1/ })).toHaveCount(0);
  await area();
  await page.keyboard.press("Enter");
  await expect(ed.getByRole("heading", { name: "Area area_1" })).toBeVisible();
});

test("a group's box is sized by its handles", async ({ page }) => {
  const { ed, drag, near } = await openMap(page);
  await ed.getByRole("list", { name: "Groups" }).getByRole("button", { name: "trees", exact: true }).click();
  await ed.getByRole("searchbox", { name: "Find a setting" }).fill("area");
  // Its left side is where the start is kept clear, 600; taken by the middle of it.
  await drag([600, 360], [900, 360]);
  await near("Area from, along the map", 900);
  await page.screenshot({ path: "test-results/map-areas-group.png" });
});

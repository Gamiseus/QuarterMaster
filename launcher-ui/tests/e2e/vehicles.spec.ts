import { expect, test, type Page } from "./fixtures";

async function openVehicles(page: Page) {
  await page.addInitScript(() => {
    window.__qmMockInit = { spriteMods: true } as never;
  });
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await page.getByRole("navigation", { name: "Main" }).getByRole("switch", { name: "Mod Engine" }).click();
  await page.getByRole("navigation", { name: "Mods in the workspace" }).getByRole("button", { name: /New Uniforms/ }).click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Vehicles" }).click();
}

test("the Vehicles view puts a vehicle together with the mod's turrets, their parents and arcs", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await openVehicles(page);
  const region = page.getByRole("region", { name: "Vehicle" });
  await expect(region.getByRole("combobox", { name: "Vehicle" })).toContainText("sherman (changed)");
  const drawing = region.getByRole("img", { name: "sherman, put together as the game draws it" });
  await expect(drawing).toBeVisible();
  // The game's images in its order, then the mod's turrets, parents first.
  const turrets = region.getByRole("list", { name: "Turrets" });
  await expect(turrets.getByRole("button")).toHaveCount(4);
  await expect(turrets).toContainText("cupola");
  await expect(turrets).toContainText("on turret, -120 to 120 degrees, range 700");
  await expect(turrets).toContainText("on cupola, points with its parent");
  await expect(region.getByRole("list", { name: "Images" })).toContainText("Body: shermanBody (the game's), box 250 x 250");
  // The commander shows only while the gunner is in.
  await expect(drawing.locator("image title", { hasText: "commander" })).toHaveCount(1);
  await region.getByRole("checkbox", { name: "Gunner in" }).click();
  await expect(drawing.locator("image title", { hasText: "commander" })).toHaveCount(0);
  await region.getByRole("checkbox", { name: "Gunner in" }).click();
  // A turret picked: its details and its turn, held inside its arc.
  await turrets.getByRole("button", { name: /cupola on turret/ }).click();
  const form = region.getByRole("group", { name: "Turret cupola", exact: true });
  await expect(form.getByRole("spinbutton", { name: "Offset x" })).toHaveValue("15");
  await expect(form.getByRole("spinbutton", { name: "Offset y" })).toHaveValue("-20");
  const slider = region.getByRole("slider", { name: "cupola turned" });
  await slider.fill("90");
  await expect(turrets).toContainText("Turned 90 degrees");
  await region.getByRole("slider", { name: "Turret turned" }).fill("45");
  // Only what something on the vehicle uses is offered: no passengers, moving or firing here.
  for (const name of ["Passengers", "Moving", "Firing"]) await expect(region.getByRole("checkbox", { name })).toHaveCount(0);
  // The turret's pivot marker picks it too.
  await drawing.getByRole("button", { name: "Turret bow_mg" }).click();
  await expect(turrets.getByRole("button", { name: /bow_mg/ })).toHaveAttribute("aria-pressed", "true");
});

test("target markers: each turret turns to its own over time, refuses one outside its arc, and one target for all", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await openVehicles(page);
  const region = page.getByRole("region", { name: "Vehicle" });
  const drawing = region.getByRole("img", { name: "sherman, put together as the game draws it" });
  await region.getByRole("combobox", { name: "Targets" }).click();
  await page.getByRole("option", { name: "One per turret" }).click();
  // One marker per turret that turns to a target, and the game turret's; a gun that points with
  // its parent fires at what its parent holds.
  for (const k of ["the game's turret", "cupola", "bow_mg"]) await expect(drawing.getByRole("button", { name: `Target for ${k}`, exact: true })).toBeVisible();
  for (const k of ["cupola_mg", "commander"]) await expect(drawing.getByRole("button", { name: `Target for ${k}`, exact: true })).toHaveCount(0);
  // The vehicle starts facing as the game spawns it: an Allied one to the right.
  await expect(region.getByText("Hull turned -90 degrees")).toBeVisible();

  // The bow gun's marker dragged behind the vehicle: outside its arc, so it stays at rest.
  const bow = drawing.getByRole("button", { name: "Target for bow_mg" });
  const box = (await drawing.boundingBox())!;
  const at = (await bow.boundingBox())!;
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height * 0.1, { steps: 8 });
  await page.mouse.up();
  const what = region.getByRole("list", { name: "What the turrets do" });
  await expect(what).toContainText("bow_mg: Its target is outside its arc.");

  // The cupola's marker moved with the keys: it turns there over time, not at once.
  await region.getByRole("list", { name: "Turrets" }).getByRole("button", { name: /^cupola on turret/ }).click();
  const turnedText = region.getByText(/^Turned -?[0-9.]+ degrees$/);
  const cupola = drawing.getByRole("button", { name: "Target for cupola", exact: true });
  await cupola.focus();
  for (let i = 0; i < 6; i++) await page.keyboard.press("Shift+ArrowRight");
  const first = await turnedText.textContent();
  await page.waitForTimeout(1600);
  const later = await turnedText.textContent();
  expect(later).not.toBe(first);

  // One target for all: a vehicle, which the soldiers-only bow gun does not take.
  await region.getByRole("combobox", { name: "Targets" }).click();
  await page.getByRole("option", { name: "One for all" }).click();
  await expect(drawing.getByRole("button", { name: "Target for all turrets" })).toBeVisible();
  await expect(drawing.getByRole("button", { name: "Target for cupola", exact: true })).toHaveCount(0);
  await region.getByRole("checkbox", { name: "Targets are vehicles" }).click();
  await expect(what).toContainText("bow_mg: It takes soldiers only.");
});

test("the zoom stays as it is when ranges or targets are shown, and Fit ranges shows the ranges whole", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openVehicles(page);
  const region = page.getByRole("region", { name: "Vehicle" });
  const drawing = region.getByRole("img", { name: "sherman, put together as the game draws it" });
  const before = await drawing.getAttribute("viewBox");
  await region.getByRole("checkbox", { name: "Ranges" }).click();
  await region.getByRole("combobox", { name: "Targets" }).click();
  await page.getByRole("option", { name: "One for all" }).click();
  expect(await drawing.getAttribute("viewBox")).toBe(before);
  await expect(region.getByText(/Ranges reach past the view/)).toBeVisible();
  await region.getByRole("combobox", { name: "Zoom" }).click();
  await page.getByRole("option", { name: "Fit ranges" }).click();
  await expect(region.getByText(/Ranges reach past the view/)).toHaveCount(0);
  const [, , w] = (await drawing.getAttribute("viewBox"))!.split(" ").map(Number);
  expect(w).toBeGreaterThan(1400);
  // The drawing fills the stage: its box is the stage's, not a square inside it.
  const svg = (await drawing.boundingBox())!;
  const stage = (await drawing.locator("..").boundingBox())!;
  expect(Math.abs(svg.width - stage.width)).toBeLessThan(4);
  expect(Math.abs(svg.height - stage.height)).toBeLessThan(4);
});

test("a turret edited in the view shows at once, saves to its file, and asks before another vehicle", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await openVehicles(page);
  const region = page.getByRole("region", { name: "Vehicle" });
  const turrets = region.getByRole("list", { name: "Turrets" });
  await expect(region.getByText("In qm.toml [vehicles.sherman].").first()).toBeVisible();
  await turrets.getByRole("button", { name: /^cupola on turret/ }).click();
  const form = region.getByRole("group", { name: "Turret cupola", exact: true });
  // Its arc and range, typed: the list and the drawing follow before anything is saved.
  await form.getByRole("spinbutton", { name: "From" }).fill("-60");
  await form.getByRole("spinbutton", { name: "From" }).press("Tab");
  await form.getByRole("spinbutton", { name: "Range" }).fill("900");
  await form.getByRole("spinbutton", { name: "Range" }).press("Tab");
  await expect(turrets).toContainText("on turret, -60 to 120 degrees, range 900");
  await expect(region.getByRole("status").filter({ hasText: "Unsaved turrets" })).toBeVisible();
  // Its pivot dragged on the drawing: the offset follows.
  const drawing = region.getByRole("img", { name: /put together as the game draws it/ });
  const pivot = drawing.getByRole("button", { name: "Turret cupola", exact: true });
  await pivot.hover(); // waits for it to stand still, then the mouse is at its middle
  const at = (await pivot.boundingBox())!;
  await page.mouse.down();
  await page.mouse.move(at.x + at.width / 2 + 40, at.y + at.height / 2, { steps: 6 });
  await page.mouse.up();
  // The hull faces right (-90), so right on the screen is up the turret's picture: y.
  await expect(form.getByRole("spinbutton", { name: "Offset y" })).not.toHaveValue("-20");
  await expect(form.getByRole("spinbutton", { name: "Offset x" })).toHaveValue("15");
  await expect(turrets.getByRole("button", { name: /^cupola on turret/ })).toHaveAttribute("aria-pressed", "true");
  // An arc end dragged: the arc follows.
  // The arc is drawn again about the moved pivot: hover waits for its handle to settle.
  await drawing.locator("[data-handle='cupola arc to']").hover();
  await page.mouse.down();
  await page.mouse.move(at.x - 60, at.y + 80, { steps: 6 });
  await page.mouse.up();
  await expect(form.getByRole("spinbutton", { name: "To" })).not.toHaveValue("120");
  // A new turret, then taken out again.
  await region.getByRole("button", { name: "Add turret" }).click();
  await expect(turrets.getByRole("button", { name: /^turret1 on turret/ })).toBeVisible();
  await region.getByRole("group", { name: "Turret turret1" }).locator("..").getByRole("button", { name: "Remove" }).click();
  await expect(turrets.getByRole("button", { name: /^turret1/ })).toHaveCount(0);

  // Another vehicle asks first; Cancel stays.
  await region.getByRole("combobox", { name: "Vehicle" }).click();
  await page.getByRole("option", { name: "jeep" }).click();
  const ask = page.getByRole("dialog", { name: "Save the vehicle's changes first?" });
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(region.getByRole("combobox", { name: "Vehicle" })).toContainText("sherman");

  await region.getByRole("button", { name: "Save", exact: true }).click();
  await expect(region.getByRole("status").filter({ hasText: "Saved the turrets to qm.toml [vehicles.sherman]." })).toBeVisible();
  await expect(region.getByRole("button", { name: "Save", exact: true })).toHaveCount(0);
  await region.getByRole("button", { name: "Reload" }).click();
  await expect(turrets).toContainText("range 900");
});

test("a turret's gun made a flamethrower the driver fires: its keys in place of a machine gun's", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1088 });
  await openVehicles(page);
  const region = page.getByRole("region", { name: "Vehicle" });
  await region.getByRole("list", { name: "Turrets" }).getByRole("button", { name: /^bow_mg/ }).click();
  const form = region.getByRole("group", { name: "Turret bow_mg", exact: true });
  await expect(form.getByRole("textbox", { name: "Fires" })).toBeVisible();
  await form.getByRole("checkbox", { name: "Flamethrower" }).click();
  await expect(form.getByRole("textbox", { name: "Fires" })).toHaveCount(0);
  await form.getByRole("spinbutton", { name: "Reach" }).fill("250");
  await form.getByRole("spinbutton", { name: "Reach" }).press("Tab");
  await form.getByRole("combobox", { name: "Fired by" }).click();
  await page.getByRole("option", { name: "the driver" }).click();
  await region.getByRole("button", { name: "Save", exact: true }).click();
  await expect(region.getByRole("status").filter({ hasText: "Saved the turrets" })).toBeVisible();
  await region.getByRole("button", { name: "Reload" }).click();
  await expect(form.getByRole("spinbutton", { name: "Reach" })).toHaveValue("250");
  await expect(form.getByRole("combobox", { name: "Fired by" })).toContainText("the driver");
  await form.screenshot({ path: "test-results/turret-flame.png" });
});

test("in action the turrets run on: the guns fire and count their rounds, and Pause holds the clock", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openVehicles(page);
  const region = page.getByRole("region", { name: "Vehicle" });
  await region.getByRole("combobox", { name: "Targets" }).click();
  await page.getByRole("option", { name: "One per turret" }).click();
  // It plays at once, and keeps going past a second.
  const pause = region.getByRole("button", { name: "Pause" });
  await expect(pause).toBeVisible();
  await expect(region.getByText(/^Running, [2-9]\.\d s$/)).toBeVisible({ timeout: 6000 });
  const what = region.getByRole("list", { name: "What the turrets do" });
  await expect(what).toContainText(/cupola_mg: Its parent's target\. \d+ rounds fired, \d+ left\./);
  await expect(what).toContainText("The game's turret:");
  await expect(region.getByText(/stops about 4 degrees counterclockwise of its target/)).toBeVisible();
  // Shots show as they are fired.
  await expect(region.getByRole("img", { name: /put together as the game draws it/ }).locator("line.tracer").first()).toBeAttached({ timeout: 3000 });
  await pause.click();
  const held = await region.getByText(/^Paused, /).textContent();
  await page.waitForTimeout(700);
  expect(await region.getByText(/^Paused, /).textContent()).toBe(held);
  await region.getByRole("button", { name: "Play" }).click();
  await expect(region.getByText(/^Running, /)).toBeVisible();
});

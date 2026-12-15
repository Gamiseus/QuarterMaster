import { expect, test, type Page } from "./fixtures";

/**
 * Window-fit rules: the page never scrolls, every scroll region ends inside
 * the window, no region scrolls inside another region that also scrolls vertically, and nothing
 * overflows sideways.
 */
async function layoutProblems(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const vh = window.innerHeight;
    const vw = window.innerWidth;
    const problems: string[] = [];
    const name = (el: Element) => {
      const label = el.getAttribute("aria-label");
      const cls = [...el.classList].filter((c) => !c.startsWith("s-") && !c.startsWith("svelte-")).join(".");
      return `${el.tagName.toLowerCase()}${cls ? `.${cls}` : ""}${label ? `[${label}]` : ""}`;
    };
    const se = document.scrollingElement as HTMLElement;
    if (se.scrollHeight > vh + 1) problems.push(`page scrolls (${se.scrollHeight} > ${vh})`);
    if (se.scrollWidth > vw + 1) problems.push(`page scrolls sideways (${se.scrollWidth} > ${vw})`);
    const main = document.querySelector("main");
    if (main && main.scrollHeight > main.clientHeight + 1) problems.push("main scrolls");
    const scrollers = [...document.querySelectorAll<HTMLElement>("body *")].filter((el) => {
      const style = getComputedStyle(el);
      return /(auto|scroll)/.test(style.overflowY) && el.scrollHeight > el.clientHeight + 1;
    });
    for (const el of scrollers) {
      const r = el.getBoundingClientRect();
      if (r.bottom > vh + 1) problems.push(`${name(el)} ends below the window (${Math.round(r.bottom)} > ${vh})`);
      const outer = scrollers.find((o) => o !== el && o.contains(el));
      if (outer) problems.push(`${name(el)} scrolls inside ${name(outer)}`);
    }
    return problems;
  });
}

async function ready(page: Page) {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "GCore" })).toBeVisible();
  await expect(page.getByRole("row", { name: "AI Tweaks" }).getByText("1 broken")).toBeVisible();
}

async function nav(page: Page, name: string) {
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name, exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
}

const SIZES = [
  { width: 1280, height: 800, scale: 1 },
  { width: 1024, height: 700, scale: 1 },
  // The largest text size must still fit.
  { width: 1280, height: 800, scale: 1.75 },
];

for (const size of SIZES) {
  test.describe(`${size.width}x${size.height}${size.scale === 1 ? "" : ` at ${size.scale * 100}% text`}`, () => {
    test.use({ viewport: { width: size.width, height: size.height } });
    if (size.scale !== 1) {
      test.beforeEach(async ({ page }) => {
        await page.addInitScript((s) => (window.__qmMockInit = { appearance: { text_scale: s } }), size.scale);
      });
    }

    test("mods screen with a long mod readme open", async ({ page }) => {
      await ready(page);
      await page.getByRole("row", { name: "Vehicle Pack" }).click();
      await expect(page.getByRole("heading", { level: 2, name: "Vehicle Pack" })).toBeVisible();
      await expect(page.getByRole("heading", { name: "Vehicle 12" })).toBeAttached();
      expect(await layoutProblems(page)).toEqual([]);
    });

    test("browse tab", async ({ page }) => {
      await ready(page);
      await page.getByRole("tab", { name: "Browse" }).click();
      await expect(page.getByRole("article", { name: "HUD Compass" })).toBeVisible();
      expect(await layoutProblems(page)).toEqual([]);
    });

    test("patches tab with a patch open", async ({ page }) => {
      await ready(page);
      await page.getByRole("tab", { name: "Patches" }).click();
      await page.getByRole("list", { name: "Changed files" }).getByRole("button", { name: /hud\.lua/ }).click();
      await page.getByRole("list", { name: "Patches in application order" }).getByRole("button", { name: /Minimap/ }).click();
      await expect(page.getByRole("region", { name: "Patch details" }).getByRole("heading", { name: "Minimap" })).toBeVisible();
      expect(await layoutProblems(page)).toEqual([]);
    });

    test("saves screen", async ({ page }) => {
      await ready(page);
      await nav(page, "Saves");
      await expect(page.getByText("Campaign day")).toBeVisible();
      expect(await layoutProblems(page)).toEqual([]);
    });

    test("diagnostics screen", async ({ page }) => {
      await ready(page);
      await nav(page, "Diagnostics");
      await expect(page.getByText("not enough memory")).toBeVisible();
      expect(await layoutProblems(page)).toEqual([]);
    });

    test("settings screen", async ({ page }) => {
      await ready(page);
      await nav(page, "Settings");
      await expect(page.getByRole("group", { name: "Start the game with" })).toBeVisible();
      expect(await layoutProblems(page)).toEqual([]);
    });

    test("add mod dialog fits the window", async ({ page }) => {
      await ready(page);
      const dialog = page.getByRole("dialog", { name: "Add mod" });
      // The screen's drop listener registers after its first render; drop again until it opens.
      await expect(async () => {
        await page.evaluate(() => window.__qmMockDrop!(["C:\\Mods\\pack.zip"]));
        await expect(dialog).toBeVisible({ timeout: 1000 });
      }).toPass();
      await expect(dialog.getByRole("radiogroup", { name: "GMenu is already installed" })).toBeVisible();
      const box = await dialog.boundingBox();
      expect(box!.y).toBeGreaterThanOrEqual(0);
      expect(box!.y + box!.height).toBeLessThanOrEqual(size.height);
      expect(await layoutProblems(page)).toEqual([]);
    });

    test("manage profiles dialog fits the window", async ({ page }) => {
      await ready(page);
      await page.getByTestId("profile-picker").click();
      await page.getByRole("menuitem", { name: "Manage profiles" }).click();
      const dialog = page.getByRole("dialog", { name: "Manage profiles" });
      await expect(dialog).toBeVisible();
      const box = await dialog.boundingBox();
      expect(box!.y).toBeGreaterThanOrEqual(0);
      expect(box!.y + box!.height).toBeLessThanOrEqual(size.height);
      expect(await layoutProblems(page)).toEqual([]);
    });
  });
}

type Box = { x: number; y: number; width: number; height: number };

function intersects(a: Box, b: Box): boolean {
  return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

/** Opens a Patches tab view by its switcher buttons. */
async function patchesView(page: Page, ...buttons: string[]) {
  await ready(page);
  await page.getByRole("tab", { name: "Patches" }).first().click();
  const views = page.getByRole("group", { name: "View" });
  for (const name of buttons) await views.getByRole("button", { name, exact: true }).click();
}

// At 1024 px the inspector sits under the center column; views that do not use it must not
// share the window with it.
test.describe("patches tab inspector at 1024x700", () => {
  test.use({ viewport: { width: 1024, height: 700 } });

  const VIEWS = [
    { buttons: ["Fixes"], region: "Fixes" },
    { buttons: ["Order", "All patches"], region: "All patches in order" },
    { buttons: ["Order", "Shared lines"], region: "Shared lines" },
  ];

  for (const v of VIEWS) {
    test(`${v.region} has no inspector over it`, async ({ page }) => {
      await patchesView(page, ...v.buttons);
      const center = page.getByRole("region", { name: v.region, exact: true });
      await expect(center).toBeVisible();
      // Still in the DOM (the wide grid keeps its track), so find it by label, not by role.
      const inspector = page.locator('[aria-label="Patch details"]');
      await expect(inspector).toBeAttached();
      await expect(inspector).toBeHidden();
      const a = await center.boundingBox();
      const b = await inspector.boundingBox();
      expect(a).not.toBeNull();
      if (b) expect(intersects(a!, b)).toBe(false);
      expect(await layoutProblems(page)).toEqual([]);
    });
  }

  test("changes view keeps the inspector under the file", async ({ page }) => {
    await patchesView(page, "Changes");
    await page.getByRole("list", { name: "Changed files" }).getByRole("button", { name: /hud\.lua/ }).click();
    const center = page.getByRole("region", { name: "File changes" });
    const inspector = page.getByRole("region", { name: "Patch details" });
    // No patch picked: no empty details beside or under the file.
    await expect(inspector).toBeHidden();
    await page.getByRole("list", { name: "Patches in application order" }).getByRole("button").first().click();
    await expect(inspector).toBeVisible();
    const a = await center.boundingBox();
    const b = await inspector.boundingBox();
    expect(intersects(a!, b!)).toBe(false);
    expect(b!.y).toBeGreaterThanOrEqual(a!.y + a!.height);
  });

  test("this file's order keeps the inspector", async ({ page }) => {
    await patchesView(page, "Changes");
    await page.getByRole("list", { name: "Patches in application order" }).getByRole("button").first().click();
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Order" }).click();
    await expect(page.getByRole("region", { name: "Patch order" })).toBeVisible();
    await expect(page.getByRole("region", { name: "Patch details" })).toBeVisible();
  });
});

test.describe("patches tab inspector at 1280x800", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  // Fixes are about the whole profile: no file list or patch details beside them.
  test("fixes view takes the whole width", async ({ page }) => {
    await patchesView(page, "Fixes");
    const fixes = page.getByRole("region", { name: "Fixes", exact: true });
    await expect(fixes).toBeVisible();
    await expect(page.getByRole("region", { name: "Patch details" })).toBeHidden();
    await expect(page.getByRole("region", { name: "Changed files" })).toBeHidden();
    const tabs = await page.getByRole("group", { name: "View" }).boundingBox();
    const a = await fixes.boundingBox();
    // It starts at the tab's left edge, under the view switcher.
    expect(Math.abs(a!.x - tabs!.x)).toBeLessThan(4);
    // Back on Changes the file list is there again, and the details once a patch is picked.
    await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Changes" }).click();
    await expect(page.getByRole("region", { name: "Changed files" })).toBeVisible();
    await page.getByRole("list", { name: "Patches in application order" }).getByRole("button").first().click();
    await expect(page.getByRole("region", { name: "Patch details" })).toBeVisible();
    await page.getByRole("button", { name: "Close patch details" }).click();
    await expect(page.getByRole("region", { name: "Patch details" })).toBeHidden();
  });
});

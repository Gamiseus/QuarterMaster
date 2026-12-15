import { expect, test, type Page } from "./fixtures";

/** The mock's pending update shows a toast that stays until dismissed; it covers the corner. */
async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await expect(ready).toHaveCount(0);
}

async function start(page: Page, url = "/") {
  await page.goto(url);
  await expect(page.getByRole("row", { name: "AI Tweaks" })).toBeVisible();
  await dismissReady(page);
}

async function openFixesView(page: Page) {
  await page.getByRole("tab", { name: "Patches" }).first().click();
  await page.getByRole("group", { name: "View" }).getByRole("button", { name: "Fixes" }).click();
  return page.getByRole("region", { name: "Fixes" });
}

const RULE = "Run Targeting before Target picker";

test.describe("fixes", () => {
  test("a resolved conflict is a fix that survives a reload and undoes from the Fixes view", async ({ page }) => {
    await start(page, "/?mockPersist=1");
    const health = page.getByTestId("health-summary");
    await expect(health).toHaveText("2 conflicts");

    await page.getByRole("row", { name: "AI Tweaks" }).click();
    const detail = page.getByRole("complementary", { name: "Mod details" });
    await detail.getByRole("tab", { name: "Patches" }).click();
    await detail.locator(".conflict", { hasText: "Targeting" }).getByRole("button", { name: "Resolve..." }).click();
    const dialog = page.getByRole("dialog", { name: "Resolve conflict" });
    const option = dialog.locator(".fix", { hasText: RULE });
    await expect(option.getByText("Resolves this conflict")).toBeVisible();
    // AI Tweaks requires GCore, so this order asks first.
    await option.getByRole("checkbox", { name: "I understand" }).click();
    await option.getByRole("button", { name: "Apply" }).click();
    await expect(dialog.getByRole("status")).toContainText(`Resolved by: ${RULE}`);
    expect(await page.evaluate(() => window.__qmMockLog?.fixes)).toEqual(["create:order:ai-targeting"]);

    // "See in Fixes" closes the resolver and shows the fix.
    await dialog.getByRole("button", { name: "See in Fixes" }).click();
    await expect(dialog).toBeHidden();
    const fixes = page.getByRole("region", { name: "Fixes" });
    const row = fixes.getByRole("list", { name: "Working fixes" }).getByRole("article", { name: RULE });
    await expect(row).toContainText("Working");
    await expect(row).toContainText("scripts/ai.lua · Targeting (AI Tweaks)");
    await expect(row).toContainText("From the conflict in scripts/ai.lua");

    // A reload is a restart: the fix and its undo are still there.
    await page.reload();
    await expect(page.getByRole("row", { name: "AI Tweaks" })).toBeVisible();
    await dismissReady(page);
    const again = await openFixesView(page);
    const kept = again.getByRole("article", { name: RULE });
    await expect(kept).toContainText("From the conflict in scripts/ai.lua");
    await expect(health).toHaveText("2 conflicts");

    await kept.getByRole("button", { name: "Undo..." }).click();
    const undo = page.getByRole("dialog", { name: `Undo "${RULE}"?` });
    await expect(undo).toContainText("Changes 1 file: scripts/ai.lua.");
    await undo.getByRole("button", { name: "Undo fix" }).click();
    await expect(undo).toBeHidden();
    await expect(again.getByText("No fixes in this profile")).toBeVisible();
    await expect(health).toHaveText("2 conflicts");
    expect(await page.evaluate(() => window.__qmMockLog?.fixes?.filter((f) => f.startsWith("undo:")).length)).toBe(1);

    // The conflict is back, so the resolver offers fixes again.
    await page.getByRole("tab", { name: "Installed" }).click();
    await page.getByRole("row", { name: "AI Tweaks" }).click();
    await detail.getByRole("tab", { name: "Patches" }).click();
    await expect(detail.locator(".conflict", { hasText: "Targeting" })).toBeVisible();
  });

  test.describe("a fix whose patch changed", () => {
    test.beforeEach(async ({ page }) => {
      await page.addInitScript(() => (window.__qmMockInit = { driftedFix: true }));
    });

    test("a write keeps the Fixes view and keyboard focus while the simulation reloads", async ({ page }) => {
      await start(page);
      const fixes = await openFixesView(page);
      const row = fixes.getByRole("list", { name: "Working fixes" }).getByRole("article", { name: RULE });
      const pause = row.getByRole("switch", { name: "Pause" });
      await pause.focus();
      await page.keyboard.press("Space");
      await expect(row).toContainText("Paused");
      // The mock's simulation ran (loading, then ready) and the view never dropped to a skeleton.
      await expect(page.getByLabel("Loading patches")).toHaveCount(0);
      await expect(page.getByTestId("launch-button")).toBeEnabled();
      await expect(pause).toBeFocused();
      await page.keyboard.press("Space");
      await expect(row).not.toContainText("Paused");
      await expect(pause).toBeFocused();
    });
  });

  test("suggestions show as pending, then listed once the check is done", async ({ page }) => {
    await page.addInitScript(() => {
      window.__qmMockInit = {
        suggestions: [{ key: "stale:hotkeys", kind: "stale", label: "Turn Hotkeys back on", drafts: [], removes: [], safe: true, fix_id: null }],
        // Pending until the test releases them, so no timer races opening the view.
        suggestionsHeld: true,
      };
    });
    await page.goto("/");
    await expect(page.getByRole("row", { name: "AI Tweaks" })).toBeVisible();
    const fixes = await openFixesView(page);
    await expect(fixes.getByRole("status")).toHaveText("Checking for suggested fixes...");
    await expect(fixes.getByRole("list", { name: "Suggested fixes" })).toHaveCount(0);
    await page.evaluate(() => window.__qmMockReleaseSuggestions?.());
    const suggested = fixes.getByRole("list", { name: "Suggested fixes" });
    await expect(suggested.getByRole("article", { name: "Turn Hotkeys back on" })).toBeVisible();
    await expect(fixes.getByText("Checking for suggested fixes...")).toHaveCount(0);
  });

  test("an older adjusted copy runs like its mod after a preview", async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { legacyCopy: true }));
    await start(page);
    const fixes = await openFixesView(page);
    const row = fixes.getByRole("list", { name: "Working fixes" }).getByRole("article", { name: "Adjusted copy of Vehicle init" });
    await row.getByRole("button", { name: "Run it like Vehicle Pack..." }).click();
    const dialog = page.getByRole("dialog", { name: 'Run "Adjusted copy of Vehicle init" like Vehicle Pack?' });
    await expect(dialog).toContainText("instead of after every mod's patches");
    // The preview: the copy's code moves to Vehicle Pack's place at the shared line.
    await expect(dialog).toContainText("Changes 1 file: main.lua.");
    expect(await page.evaluate(() => window.__qmMockLog?.fixes)).toEqual([]);
    await dialog.getByRole("button", { name: "Run it like Vehicle Pack" }).click();
    await expect(dialog).toBeHidden();
    await expect(row).toContainText("Working");
    await expect(row.getByRole("button", { name: /^Run it like/ })).toHaveCount(0);
    expect(await page.evaluate(() => window.__qmMockLog?.fixes)).toEqual(["create:adjusted_copy_run_as:vehicle-init"]);
  });

  test("a fix made before a game update needs review; keeping it settles it", async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { gameUpdated: true }));
    await start(page);
    await expect(page.getByTestId("fix-summary")).toHaveText("1 fix to review");
    const fixes = await openFixesView(page);
    const row = fixes.getByRole("list", { name: "Fixes that need your attention" }).getByRole("article", { name: "Turn off Hotkeys" });
    await expect(row).toContainText("The game changed since you made this fix");
    await row.getByRole("button", { name: "Review..." }).click();
    const review = page.getByRole("dialog", { name: 'Review "Turn off Hotkeys"' });
    const files = review.getByRole("region", { name: "Game files that changed" });
    await expect(files).toContainText("scripts/ui/keys.lua changed");
    await review.getByRole("button", { name: "Keep it off" }).click();
    await expect(review).toBeHidden();
    await expect(fixes.getByRole("list", { name: "Working fixes" }).getByRole("article", { name: "Turn off Hotkeys" })).toContainText("Working");
    await expect(page.getByTestId("fix-summary")).toHaveCount(0);
    expect(await page.evaluate(() => window.__qmMockLog?.fixes)).toEqual(["accept:fx_9a3e0c0ffee4"]);
  });

  test("undoing a load order fix warns that the allied faction changes", async ({ page }) => {
    await page.addInitScript(() => (window.__qmMockInit = { factionOrder: true }));
    await start(page);
    const fixes = await openFixesView(page);
    const row = fixes.getByRole("article", { name: "Load Vehicle Pack before AI Tweaks" });
    await row.getByRole("button", { name: "Undo..." }).click();
    const undo = page.getByRole("dialog", { name: 'Undo "Load Vehicle Pack before AI Tweaks"?' });
    await expect(undo.getByText("This changes which faction a side plays as.")).toBeVisible();
    await expect(undo).toContainText("The Allies would play as Blue Army (from AI Tweaks) instead of Red Army (from Vehicle Pack).");
    await expect(undo).toContainText("Switching factions resets that side's unlocks in your save.");
    await expect(undo).not.toContainText("The game code does not change.");
  });
});

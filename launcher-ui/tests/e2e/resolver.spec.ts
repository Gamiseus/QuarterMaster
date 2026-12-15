import { expect, test, type Page } from "./fixtures";

/** The mock's pending update shows a toast that stays until dismissed; it covers the corner. */
async function dismissReady(page: Page) {
  const ready = page.locator(".toast", { hasText: "mod update is ready" });
  await expect(ready).toBeVisible();
  await ready.getByRole("button", { name: "Dismiss" }).click();
  await expect(ready).toHaveCount(0);
}

test("resolve a broken anchor by moving it to another line, then undo", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("row", { name: "AI Tweaks" })).toBeVisible();
  await dismissReady(page);
  const health = page.getByTestId("health-summary");
  await expect(health).toHaveText("2 conflicts");

  await page.getByRole("row", { name: "AI Tweaks" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("tab", { name: "Patches" }).click();
  const row = detail.locator(".conflict", { hasText: "Targeting" });
  await row.getByRole("button", { name: "Resolve..." }).click();

  const dialog = page.getByRole("dialog", { name: "Resolve conflict" });
  await expect(dialog.getByRole("region", { name: "What happened" })).toContainText(
    'GCore replaces line 5 of scripts/ai.lua. AI Tweaks replaces that line too, so "Targeting" can no longer find it.',
  );
  await expect(dialog.getByText("Resolves this conflict").first()).toBeVisible();

  // Targeting replaces its line: no place inside GCore's change, a move makes an adjusted copy.
  await expect(dialog.getByText(/"Targeting" replaces its line, so it cannot go inside GCore's change/)).toBeVisible();
  await expect(dialog.getByText(/Anchor on GCore's new line/)).toHaveCount(0);
  await dialog.getByRole("button", { name: "Move to another line..." }).click();
  const lines = dialog.getByRole("list", { name: "Lines to anchor on" });
  await lines.getByRole("button", { name: /gcore\.pickTarget/ }).click();
  await dialog.getByRole("button", { name: "After the line" }).click();
  const picker = dialog.locator(".picker");
  await expect(picker.getByText("Resolves this conflict")).toBeVisible();
  await picker.getByRole("button", { name: "Apply" }).click();

  await expect(dialog.getByRole("status")).toContainText("Resolved by: Adjusted copy of Targeting");
  await expect(health).toHaveText("1 conflict");

  await dialog.getByRole("button", { name: "Undo" }).click();
  await expect(health).toHaveText("2 conflicts");
  await dialog.getByRole("button", { name: "Close" }).last().click();
});

test("the conflict count opens the Patches tab", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: /2 conflicts\. Open the Patches tab/ }).click();
  await expect(page.getByRole("tab", { name: "Patches", selected: true }).first()).toBeVisible();
});

test("reordering from the resolver writes an order rule", async ({ page }) => {
  await page.goto("/");
  await dismissReady(page);
  await page.getByRole("row", { name: "AI Tweaks" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("tab", { name: "Patches" }).click();
  await detail.locator(".conflict", { hasText: "Targeting" }).getByRole("button", { name: "Resolve..." }).click();
  const dialog = page.getByRole("dialog", { name: "Resolve conflict" });
  const fix = dialog.locator(".fix", { hasText: "Run Targeting before Target picker" });
  await expect(fix.getByText("Resolves this conflict")).toBeVisible();
  await expect(fix.getByText("1 new conflict")).toBeVisible();
  // AI Tweaks requires GCore: running its patch first warns and asks first.
  await expect(fix.getByText("AI Tweaks requires GCore; this runs AI Tweaks's patch before GCore's.")).toBeVisible();
  await expect(fix.getByRole("button", { name: "Apply" })).toBeDisabled();
  await fix.getByRole("checkbox", { name: "I understand" }).click();
  await fix.getByRole("button", { name: "Apply" }).click();
  await expect(dialog.getByRole("status")).toContainText("Resolved by: Run Targeting before Target picker");
  expect(await page.evaluate(() => window.__qmMockLog?.orderRules)).toEqual([{ patch: "ai-targeting", before: ["core-targets"], after: [] }]);
});

test("resolve the Halt split by running the patch as separate edits, then undo", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { haltSplit: true }));
  await page.goto("/");
  await dismissReady(page);
  const health = page.getByTestId("health-summary");
  await expect(health).toHaveText("3 conflicts");

  await page.getByRole("row", { name: "AI Tweaks" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("tab", { name: "Patches" }).click();
  await detail.locator(".conflict", { hasText: "Clear path on Halt" }).getByRole("button", { name: "Resolve..." }).click();

  const dialog = page.getByRole("dialog", { name: "Resolve conflict" });
  await expect(dialog.getByRole("region", { name: "What happened" })).toContainText(
    'GCore adds code between the lines "Clear path on Halt" looks for at line 2 of scripts/halt.lua',
  );
  // One offer, from the region options, previewed as the ApplyAs fix.
  const edits = dialog.locator(".fix", { hasText: "Run Clear path on Halt as separate edits" });
  await expect(edits).toHaveCount(1);
  await expect(edits).toContainText(`AI Tweaks's 2 new lines go in after "u.ty = u.y"; GCore's lines next to them stay`);
  await expect(edits.getByText("Resolves this conflict")).toBeVisible();
  await edits.getByRole("button", { name: "Run Clear path on Halt as separate edits" }).click();
  await expect(edits.getByRole("region", { name: "Changes in scripts/halt.lua" })).toContainText("u.haltTimer = 0");
  await edits.getByRole("button", { name: "Apply" }).click();

  await expect(dialog.getByRole("status")).toContainText("Resolved by: Run Clear path on Halt as separate edits");
  await expect(health).toHaveText("2 conflicts");
  expect(await page.evaluate(() => window.__qmMockLog?.fixes ?? [])).toEqual(["create:apply_as:halt-path"]);

  await dialog.getByRole("button", { name: "Undo" }).click();
  await expect(health).toHaveText("3 conflicts");
  await dialog.getByRole("button", { name: "Close" }).last().click();
});

test("a line that would stop the file compiling cannot be applied", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { regionConflict: true, breaksOn: "u.path = nil" }));
  await page.goto("/");
  await dismissReady(page);
  await page.getByRole("row", { name: "AI Tweaks" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("tab", { name: "Patches" }).click();
  await detail.locator(".conflict", { hasText: "Halt reset" }).getByRole("button", { name: "Resolve..." }).click();
  const dialog = page.getByRole("dialog", { name: "Resolve conflict" });
  await dialog.getByRole("button", { name: "Pick a line inside GCore's change..." }).click();
  await dialog.getByRole("list", { name: "Lines in GCore's change" }).getByRole("button", { name: /u\.path = nil/ }).click();
  const picker = dialog.locator(".picker");
  await expect(picker.getByText("Breaks scripts/orders.lua")).toBeVisible();
  await expect(picker.getByRole("button", { name: "Apply" })).toBeDisabled();
  expect(await page.evaluate(() => window.__qmMockLog?.fixes ?? [])).toEqual([]);
});

test("place code inside another mod's change from the region options, then undo", async ({ page }) => {
  await page.addInitScript(() => (window.__qmMockInit = { regionConflict: true }));
  await page.goto("/");
  await dismissReady(page);
  const health = page.getByTestId("health-summary");
  await expect(health).toHaveText("3 conflicts");

  await page.getByRole("row", { name: "AI Tweaks" }).click();
  const detail = page.getByRole("complementary", { name: "Mod details" });
  await detail.getByRole("tab", { name: "Patches" }).click();
  await detail.locator(".conflict", { hasText: "Halt reset" }).getByRole("button", { name: "Resolve..." }).click();

  const dialog = page.getByRole("dialog", { name: "Resolve conflict" });
  await expect(dialog.getByRole("region", { name: "What happened" })).toContainText(
    'GCore replaces line 5 of scripts/orders.lua with 2 lines of its own. AI Tweaks adds code after that line, so "Halt reset" can no longer find it.',
  );
  // Both edges of GCore's change are greyed: it leaves an if open.
  const after = dialog.locator(".fix", { hasText: "Put it after GCore's change" });
  await expect(after.getByText("Cannot be used: would run only when u.spamTimer <= 0.")).toBeVisible();
  await expect(after.getByRole("button", { name: "Apply" })).toBeDisabled();
  const before = dialog.locator(".fix", { hasText: "Put it before GCore's change" });
  await expect(before.getByText(/Cannot be used: GCore does not close every block it opens/)).toBeVisible();
  await expect(before.getByRole("button", { name: "Apply" })).toBeDisabled();

  await dialog.getByRole("button", { name: "Pick a line inside GCore's change..." }).click();
  const lines = dialog.getByRole("list", { name: "Lines in GCore's change" });
  await expect(lines.getByRole("button", { name: /Start of GCore's change/ })).toBeDisabled();
  await expect(lines.getByRole("button", { name: /End of GCore's change/ })).toBeDisabled();
  await lines.getByRole("button", { name: /u\.path = nil/ }).click();
  const picker = dialog.locator(".picker");
  await expect(picker.getByText("Resolves this conflict")).toBeVisible();
  await picker.getByRole("button", { name: "Apply" }).click();

  await expect(dialog.getByRole("status")).toContainText("Resolved by: Put Halt reset inside GCore's change");
  await expect(health).toHaveText("2 conflicts");
  expect(await page.evaluate(() => window.__qmMockLog?.fixes)).toContain("create:anchor:ai-halt");

  await dialog.getByRole("button", { name: "Undo" }).click();
  await expect(health).toHaveText("3 conflicts");
});

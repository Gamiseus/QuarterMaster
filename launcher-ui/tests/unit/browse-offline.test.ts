import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/svelte";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    catalogGet: vi.fn(),
    catalogRefresh: vi.fn(() => ok(1)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { catalog } from "../../src/lib/stores/catalog.svelte";
import BrowseTab from "../../src/screens/mods/browse/BrowseTab.svelte";
import { renderWithTooltips } from "./harness/render";

function result(offline: boolean, copy_from: string | null, error_message: string | null = null) {
  return {
    status: "ready" as const,
    data: { catalog: [], total_count: 0, is_cached: offline, query: "", rate_limited: false, error_message, offline, copy_from },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  catalog.reset();
});

describe("browse offline", () => {
  it("offline_copy_note_shows_time", async () => {
    vi.mocked(commands.catalogGet).mockImplementation(() => ok(result(true, "2026-11-05T18:30:00Z")) as never);
    renderWithTooltips(BrowseTab);
    const title = await screen.findByText(/^Offline copy from /);
    expect(title.textContent).toMatch(/2026/);
    const note = title.closest(".callout") as HTMLElement;
    expect(within(note).getByRole("button", { name: "Refresh" })).toBeTruthy();
  });

  it("no copy at all says the list could not load", async () => {
    vi.mocked(commands.catalogGet).mockImplementation(() => ok(result(true, null, "The mod list could not be loaded.")) as never);
    renderWithTooltips(BrowseTab);
    expect(await screen.findByText("Could not load the mod list.")).toBeTruthy();
    expect(screen.queryByText(/^Offline copy from /)).toBeNull();
  });

  it("online shows no note", async () => {
    vi.mocked(commands.catalogGet).mockImplementation(() => ok(result(false, "2026-11-06T09:00:00Z")) as never);
    renderWithTooltips(BrowseTab);
    await screen.findByText("No mods match.");
    expect(screen.queryByText(/Offline copy/)).toBeNull();
  });
});

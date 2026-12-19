import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CatalogEntry, CatalogQuery, CatalogResult } from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    catalogGet: vi.fn(),
    catalogRefresh: vi.fn(),
    catalogInstall: vi.fn(),
    catalogInstallVersion: vi.fn(),
  },
}));

import { commands } from "../../src/lib/bindings";
import { formatLicense, formatUpdated, topicOptions } from "../../src/lib/catalog/format";
import { catalog } from "../../src/lib/stores/catalog.svelte";

function entry(id: string, topics: string[] = []): CatalogEntry {
  return {
    id,
    name: id,
    repo_full_name: `owner/${id}`,
    owner: "owner",
    description: "",
    stargazers_count: 0,
    forks_count: 0,
    updated_at: "2026-10-12T09:00:00Z",
    html_url: `https://github.com/owner/${id}`,
    topics,
    license: null,
    source_type: "GitHub",
    latest_release_tag: null,
    latest_version: null,
    download_url: null,
    download_asset_name: null,
    installed: false,
    installed_version: null,
    installed_newer: false,
    update_key: null,
    listing: "registered",
    versions: [],
  };
}

function result(entries: CatalogEntry[]): CatalogResult {
  return {
    catalog: entries,
    total_count: entries.length,
    is_cached: true,
    query: "",
    rate_limited: false,
    error_message: null,
    offline: false,
    copy_from: null,
  };
}

const ready = (entries: CatalogEntry[]) => ok({ status: "ready" as const, data: result(entries) });
const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  vi.clearAllMocks();
  catalog.reset();
  vi.mocked(commands.catalogGet).mockImplementation(() => ready([]));
});

afterEach(() => vi.useRealTimers());

describe("catalog format", () => {
  it("format_updated_and_license", () => {
    expect(formatUpdated("Live")).toBe("Live");
    expect(formatUpdated("2026-10-12T09:00:00Z")).toBe("12 Oct 2026");
    expect(formatUpdated("not a date")).toBe("not a date");
    expect(formatLicense("MIT")).toBe("MIT");
    expect(formatLicense("NOASSERTION")).toBe("No license");
    expect(formatLicense(null)).toBe("No license");
  });

  it("topic_options_unique_sorted", () => {
    expect(topicOptions([entry("a", ["ui", "hud"]), entry("b", ["hud", "ai"]), entry("c")])).toEqual(["ai", "hud", "ui"]);
  });
});

describe("catalog store", () => {
  it("catalog_store_drops_stale_result", async () => {
    let first!: (v: unknown) => void;
    vi.mocked(commands.catalogGet)
      .mockImplementationOnce(() => new Promise((r) => (first = r)) as never)
      .mockImplementationOnce(() => ready([entry("new")]));
    const slow = catalog.load();
    await catalog.load();
    first({ status: "ok", data: { status: "ready", data: result([entry("old")]) } });
    await slow;
    expect(catalog.result).toMatchObject({ status: "ready", data: { catalog: [{ id: "new" }] } });
  });

  it("catalog_store_reloads_on_catalog_and_mods", async () => {
    catalog.handle({ type: "invalidated", scope: "catalog" });
    expect(commands.catalogGet).not.toHaveBeenCalled(); // not opened yet: stays lazy
    catalog.ensureLoaded();
    await flush();
    expect(commands.catalogGet).toHaveBeenCalledTimes(1);
    catalog.handle({ type: "invalidated", scope: "catalog" });
    catalog.handle({ type: "invalidated", scope: "mods" });
    catalog.handle({ type: "invalidated", scope: "saves" });
    await flush();
    expect(commands.catalogGet).toHaveBeenCalledTimes(3);
  });

  it("set_text_debounces", async () => {
    vi.useFakeTimers();
    catalog.ensureLoaded();
    await vi.advanceTimersByTimeAsync(0);
    catalog.setText("h");
    catalog.setText("hu");
    catalog.setText("hud ");
    expect(catalog.text).toBe("hud ");
    await vi.advanceTimersByTimeAsync(249);
    expect(commands.catalogGet).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(commands.catalogGet).toHaveBeenCalledTimes(2);
    expect(vi.mocked(commands.catalogGet).mock.calls[1][0]).toEqual<CatalogQuery>({ text: "hud", topic: null, source: null });
  });

  it("topic_and_source_filters_set_query", async () => {
    catalog.ensureLoaded();
    catalog.setTopic("hud");
    catalog.setSource("NexusMods");
    await flush();
    expect(vi.mocked(commands.catalogGet).mock.lastCall?.[0]).toEqual({ text: null, topic: "hud", source: "NexusMods" });
    catalog.clearFilters();
    await flush();
    expect(vi.mocked(commands.catalogGet).mock.lastCall?.[0]).toEqual({ text: null, topic: null, source: null });
    expect(catalog.text).toBe("");
  });

  it("collects topics across filtered results", async () => {
    vi.mocked(commands.catalogGet)
      .mockImplementationOnce(() => ready([entry("a", ["ui"]), entry("b", ["ai"])]))
      .mockImplementationOnce(() => ready([entry("a", ["ui"])]));
    await catalog.load();
    catalog.setTopic("ui");
    await flush();
    expect(catalog.topics).toEqual(["ai", "ui"]);
  });

  it("starts a tracked refresh when the backend has no catalog yet", async () => {
    vi.mocked(commands.catalogGet).mockImplementation(() => ok({ status: "loading" as const }));
    vi.mocked(commands.catalogRefresh).mockImplementation(() => new Promise(() => {}));
    await catalog.load();
    await catalog.load();
    expect(commands.catalogRefresh).toHaveBeenCalledTimes(1);
  });

  it("installs by download url without a mod id", async () => {
    vi.mocked(commands.catalogInstall).mockImplementation(() => new Promise(() => {}));
    void catalog.install({ ...entry("owner_hud"), download_url: "https://github.com/owner/hud/releases/download/v1/hud.zip" });
    await flush();
    expect(commands.catalogInstall).toHaveBeenCalledWith("https://github.com/owner/hud/releases/download/v1/hud.zip", null);
  });

  it("installs a picked version (a beta) by its own download url", async () => {
    vi.mocked(commands.catalogInstallVersion).mockImplementation(() => new Promise(() => {}));
    const beta = { version: "2.0.0-beta.1", release_tag: "v2.0.0-beta.1", released_at: "", prerelease: true, download_url: "https://github.com/owner/hud/releases/download/v2.0.0-beta.1/hud.zip", skipped: null };
    void catalog.installVersion({ ...entry("owner_hud"), download_url: "https://github.com/owner/hud/releases/download/v1/hud.zip", versions: [beta] }, beta);
    await flush();
    expect(commands.catalogInstallVersion).toHaveBeenCalledWith(beta.download_url);
    expect(commands.catalogInstall).not.toHaveBeenCalled();
  });
});

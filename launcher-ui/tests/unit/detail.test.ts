import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { ConflictResolutionSuggestion, DetectedConflict, ModDetail, ModPatchStatus } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    modDetail: vi.fn(),
    modPatchesGet: vi.fn(),
    modFiles: vi.fn(() => ok({ files: [{ path: "qm.toml", size_bytes: 10 }], total_files: 1, total_bytes: 10 })),
    patchSetEnabled: vi.fn(() => ok(null)),
    conflictResolve: vi.fn(() => ok(null)),
    modConfigSet: vi.fn((_id: string, values: Record<string, unknown>) => ok(values)),
    modConfigReset: vi.fn(() => ok({})),
    urlOpen: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { emitMock } from "../../src/lib/events";
import { guardLinks } from "../../src/lib/external";
import { renderMarkdown } from "../../src/lib/markdown";
import { rowBadges } from "../../src/lib/modlist/status";
import { app } from "../../src/lib/stores/app.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { patches } from "../../src/lib/stores/patches.svelte";
import DetailPanel from "../../src/screens/mods/detail/DetailPanel.svelte";
import { modsView } from "../../src/screens/mods/mods-view.svelte";
import { renderWithTooltips } from "./harness/render";

const swap: ConflictResolutionSuggestion = {
  tier: "swap_mod_order",
  move_mod_id: "alpha",
  before_mod_id: "beta",
  move_patch_id: "p-hud",
  suggested_priority: 25,
  explanation: "Load Alpha after Beta.",
};

const winner: ConflictResolutionSuggestion = {
  tier: "select_winner",
  patch_a_id: "p-hud",
  mod_a_id: "alpha",
  patch_b_id: "p-other",
  mod_b_id: "beta",
  explanation: "Pick which patch is kept.",
};

const conflict: DetectedConflict = {
  id: "c1",
  severity: "warning",
  kind: "same_anchor",
  target_file: "hud.lua",
  mod_a_id: "alpha",
  mod_b_id: "beta",
  patch_a_id: "p-hud",
  patch_b_id: "p-other",
  description: "Both patches replace the same line in hud.lua.",
  suggestions: [swap, winner],
};

const patchList: ModPatchStatus[] = [
  { patch_id: "p-hud", name: "HUD", target_file: "hud.lua", state: "applied", conflicts: [conflict] },
  { patch_id: "p-ai", name: "Targeting", target_file: "ai.lua", state: "broken", conflicts: [] },
];

const summary = mod("alpha", { name: "Alpha", version: "1.2.0", authors: ["Ann"], has_config: true });

function detail(overrides: Partial<ModDetail> = {}): ModDetail {
  return {
    summary,
    manifest: { id: "alpha", name: "Alpha", version: "1.2.0", relationships: { requires: { core: ">=1.0" } } },
    readme_md: "# Hello\n\n<script>alert(1)</script>\n\nSee [docs](https://example.com/docs).",
    changelog_md: "- Fixed things",
    config_schema: {
      mod_id: "alpha",
      name: "Alpha",
      options: [
        {
          id: "fast",
          label: "Fast mode",
          option_type: "checkbox",
          default: false,
          description: null,
          options: [],
          labels: [],
          min: null,
          max: null,
          step: null,
          show_if: null,
          button_text: null,
          aliases: [],
        },
      ],
      modes: [],
      pages: [],
      keybinds: [],
    },
    saved_config: {},
    security_report: { capabilities: [], findings: [], has_high_risk: false },
    integrity: { is_pristine: true, modified: [], missing: [], untracked: [] },
    asset_files: [],
    ...overrides,
  };
}

function renderPanel() {
  return renderWithTooltips(DetailPanel, { mod: summary, canMutate: true });
}

beforeEach(() => {
  vi.clearAllMocks();
  app.startupDone = true;
  patches.reset();
  modsView.detailTab = "overview";
  loadOrder.resolution = { status: "loading" };
  vi.mocked(commands.modDetail).mockReset();
  vi.mocked(commands.modDetail).mockImplementation(() => ok(detail()));
  vi.mocked(commands.modPatchesGet).mockReset();
  vi.mocked(commands.modPatchesGet).mockImplementation(() => ok({ status: "ready" as const, data: patchList }));
});

describe("markdown", () => {
  it("an image inside a link renders inside the one outer link", () => {
    const host = document.createElement("div");
    host.innerHTML = renderMarkdown("[![a](https://img/x.svg)](https://t)");
    const links = host.querySelectorAll("a");
    expect(links).toHaveLength(1);
    expect(links[0].getAttribute("href")).toBe("https://t");
    expect(links[0].querySelector("img")?.getAttribute("alt")).toBe("a");
    host.innerHTML = renderMarkdown("[![a](http://img/x.svg)](https://t)");
    expect(host.querySelectorAll("a")).toHaveLength(1);
    expect(host.querySelector("img")).toBeNull();
    expect(host.textContent?.trim()).toBe("a");
  });
});

describe("link guard", () => {
  it("opens https links with the opener and ignores other schemes", async () => {
    const host = document.createElement("div");
    host.innerHTML = '<a href="https://example.com/x">web</a><a href="file:///C:/Windows/notepad.exe">file</a>';
    document.body.append(host);
    const dispose = guardLinks(host);
    const [web, file] = host.querySelectorAll("a");

    const webClick = new MouseEvent("click", { bubbles: true, cancelable: true });
    web.dispatchEvent(webClick);
    expect(webClick.defaultPrevented).toBe(true);
    await waitFor(() => expect(commands.urlOpen).toHaveBeenCalledWith("https://example.com/x"));

    const fileClick = new MouseEvent("click", { bubbles: true, cancelable: true });
    file.dispatchEvent(fileClick);
    expect(fileClick.defaultPrevented).toBe(true);
    expect(commands.urlOpen).toHaveBeenCalledTimes(1);
    dispose();
    host.remove();
  });

  it("normalises uppercase https and ignores javascript: and protocol-relative hrefs", async () => {
    const host = document.createElement("div");
    host.innerHTML =
      '<a href="HTTPS://Example.COM/A">upper</a><a href="javascript:alert(1)">js</a><a href="//evil.example/x">rel</a>';
    document.body.append(host);
    const dispose = guardLinks(host);
    const [upper, js, rel] = host.querySelectorAll("a");
    for (const link of [js, rel]) {
      const ev = new MouseEvent("click", { bubbles: true, cancelable: true });
      link.dispatchEvent(ev);
      expect(ev.defaultPrevented).toBe(true);
    }
    upper.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    await waitFor(() => expect(commands.urlOpen).toHaveBeenCalledWith("https://example.com/A"));
    expect(commands.urlOpen).toHaveBeenCalledTimes(1);
    dispose();
    host.remove();
  });
});

describe("detail panel", () => {
  it("renders the readme through renderMarkdown without scripts", async () => {
    const { container } = renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    expect(container.querySelector("script")).toBeNull();
    expect(screen.getByText("<script>alert(1)</script>")).toBeTruthy();
    expect(screen.getByText("Ann")).toBeTruthy();
  });

  it("clicking an https readme link calls urlOpen", async () => {
    renderPanel();
    const link = await screen.findByRole("link", { name: "docs" });
    await fireEvent.click(link);
    await waitFor(() => expect(commands.urlOpen).toHaveBeenCalledWith("https://example.com/docs"));
  });

  it("shows the Options tab only when the mod has config", async () => {
    renderWithTooltips(DetailPanel, { mod: { ...summary, has_config: false }, canMutate: true });
    await screen.findByRole("heading", { name: "Hello" });
    expect(screen.queryByRole("tab", { name: "Options" })).toBeNull();
    expect(screen.getByRole("tab", { name: "Security" })).toBeTruthy();
  });

  it("Options Save sends only changed values", async () => {
    const user = userEvent.setup();
    renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    await user.click(screen.getByRole("tab", { name: "Options" }));
    await user.click(await screen.findByRole("switch", { name: "Fast mode" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.modConfigSet).toHaveBeenCalledWith("alpha", { fast: true }));
    await user.click(screen.getByRole("button", { name: "Safe reset" }));
    await waitFor(() => expect(commands.modConfigReset).toHaveBeenCalledWith("alpha", "safe"));
  });

  it("Patches tab shows a Broken badge and toggles a patch", async () => {
    const user = userEvent.setup();
    renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    await user.click(screen.getByRole("tab", { name: "Patches" }));
    const row = (await screen.findByText("Targeting")).closest("li") as HTMLElement;
    expect(within(row).getByText("Broken")).toBeTruthy();
    await user.click(screen.getByRole("switch", { name: "Enable HUD" }));
    await waitFor(() => expect(commands.patchSetEnabled).toHaveBeenCalledWith("p-hud", false));
  });

  it("a patch switch is disabled while its toggle is in flight", async () => {
    const user = userEvent.setup();
    let finish!: (v: unknown) => void;
    vi.mocked(commands.patchSetEnabled).mockImplementationOnce(() => new Promise((r) => (finish = r)) as never);
    renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    await user.click(screen.getByRole("tab", { name: "Patches" }));
    const toggle = await screen.findByRole("switch", { name: "Enable HUD" });
    await user.click(toggle);
    await waitFor(() => expect((toggle as HTMLInputElement).disabled).toBe(true));
    finish({ status: "ok", data: null });
    await waitFor(() => expect((toggle as HTMLInputElement).disabled).toBe(false));
  });

  it("Options shows a submenu as a group that opens, and honours show_if", async () => {
    const user = userEvent.setup();
    const option = detail().config_schema!.options[0];
    vi.mocked(commands.modDetail).mockImplementation(() =>
      ok(
        detail({
          config_schema: {
            mod_id: "alpha",
            name: "Alpha",
            options: [
              { ...option, id: "fine", label: "Fine Tuning", default: false },
              { ...option, id: "detail", label: "Detail", default: true, show_if: { option_id: "fine", equals: [true] } },
              { ...option, id: "advanced", label: "Advanced", option_type: "submenu", default: null, description: "More settings" },
              { ...option, id: "inside", label: "Inside", default: false, submenu: "advanced" },
            ],
            modes: [],
            pages: [],
            keybinds: [],
          },
          saved_config: {},
        }),
      ),
    );
    renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    await user.click(screen.getByRole("tab", { name: "Options" }));
    const fine = await screen.findByRole("switch", { name: "Fine Tuning" });
    expect(screen.queryByRole("switch", { name: "Detail" })).toBeNull();
    await user.click(fine);
    expect(await screen.findByRole("switch", { name: "Detail" })).toBeTruthy();

    const group = screen.getByText("Advanced").closest("details") as HTMLDetailsElement;
    expect(group.open).toBe(false);
    expect(within(group).getByText("More settings")).toBeTruthy();
    await user.click(screen.getByText("Advanced"));
    expect(group.open).toBe(true);
    await user.click(within(group).getByRole("switch", { name: "Inside" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(commands.modConfigSet).toHaveBeenCalledWith("alpha", { fine: true, inside: true }),
    );
  });

  it("read-only options without a value show Not set, a separator only its heading", async () => {
    const user = userEvent.setup();
    const base = detail();
    const option = base.config_schema!.options[0];
    vi.mocked(commands.modDetail).mockImplementation(() =>
      ok(
        detail({
          config_schema: {
            mod_id: "alpha",
            name: "Alpha",
            options: [
              option,
              { ...option, id: "hdr", label: "Display", option_type: "separator", default: null },
              { ...option, id: "speed", label: "Speed", option_type: "slider", default: null },
            ],
            modes: [],
            pages: [],
            keybinds: [],
          },
        }),
      ),
    );
    renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    await user.click(screen.getByRole("tab", { name: "Options" }));
    expect(await screen.findByText("Display")).toBeTruthy();
    // One: the slider's.
    expect(screen.getByText("Not set").parentElement?.textContent).toContain("Speed");
  });

  async function numberField(
    range: { default: number; min?: number; max?: number },
    saved: Record<string, number> = {},
    clear = true,
  ) {
    const option = detail().config_schema!.options[0];
    vi.mocked(commands.modDetail).mockImplementation(() =>
      ok(
        detail({
          config_schema: {
            mod_id: "alpha",
            name: "Alpha",
            options: [
              {
                ...option,
                id: "scale",
                label: "Scale",
                option_type: "slider",
                default: range.default,
                min: range.min ?? null,
                max: range.max ?? null,
                button_text: null,
                aliases: [],
              },
            ],
            modes: [],
            pages: [],
            keybinds: [],
          },
          saved_config: saved,
        }),
      ),
    );
    const user = userEvent.setup();
    renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    await user.click(screen.getByRole("tab", { name: "Options" }));
    const input = (await screen.findByLabelText("Scale")) as HTMLInputElement;
    if (clear) await user.clear(input);
    return { user, input };
  }

  it("clearing an unedited out-of-range saved value then blurring restores it unchanged", async () => {
    const { user, input } = await numberField({ default: 5, min: 0, max: 100 }, { scale: 150 });
    await user.tab();
    await waitFor(() => expect(input.value).toBe("150"));
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("a minus sign over an unedited out-of-range saved value then blurring restores it unchanged", async () => {
    const { user, input } = await numberField({ default: 5, min: 0, max: 100 }, { scale: 150 });
    await user.type(input, "-");
    await user.tab();
    await waitFor(() => expect(input.value).toBe("150"));
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("Save with focus still in an out-of-range field sends the clamped value", async () => {
    const { user, input } = await numberField({ default: 5, min: 0, max: 20 });
    await user.type(input, "99");
    expect(document.activeElement).toBe(input);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.modConfigSet).toHaveBeenCalledWith("alpha", { scale: 20 }));
  });

  it("typing below min is not clamped mid-entry", async () => {
    const { user, input } = await numberField({ default: 50, min: 10, max: 100 });
    await user.type(input, "25");
    expect(input.value).toBe("25");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.modConfigSet).toHaveBeenCalledWith("alpha", { scale: 25 }));
  });

  it("a decimal above min can be typed digit by digit", async () => {
    const { user, input } = await numberField({ default: 1, min: 0.5, max: 2 });
    await user.type(input, "0.75");
    expect(input.value).toBe("0.75");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.modConfigSet).toHaveBeenCalledWith("alpha", { scale: 0.75 }));
  });

  it("a value above max is clamped on blur and saved clamped", async () => {
    const { user, input } = await numberField({ default: 5, min: 0, max: 20 });
    await user.type(input, "99");
    await user.tab();
    await waitFor(() => expect(input.value).toBe("20"));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(commands.modConfigSet).toHaveBeenCalledWith("alpha", { scale: 20 }));
  });

  it("refetches the open mod's detail on a mods invalidation, without a loading flash", async () => {
    vi.stubEnv("VITE_MOCK", "1");
    try {
      renderPanel();
      await screen.findByRole("heading", { name: "Hello" });
      expect(commands.modDetail).toHaveBeenCalledTimes(1);
      vi.mocked(commands.modDetail).mockImplementation(() => ok(detail({ readme_md: "# Updated" })));
      emitMock({ type: "invalidated", scope: "saves" });
      emitMock({ type: "invalidated", scope: "mods" });
      expect(screen.queryByLabelText("Loading mod details")).toBeNull();
      expect(await screen.findByRole("heading", { name: "Updated" })).toBeTruthy();
      expect(commands.modDetail).toHaveBeenCalledTimes(2);
      expect(commands.modDetail).toHaveBeenLastCalledWith("alpha");
    } finally {
      vi.unstubAllEnvs();
    }
  });

  it("quiet_refetch_error_keeps_detail", async () => {
    vi.stubEnv("VITE_MOCK", "1");
    try {
      renderPanel();
      await screen.findByRole("heading", { name: "Hello" });
      vi.mocked(commands.modDetail).mockImplementation(
        () => Promise.resolve({ status: "error" as const, error: { kind: "io", message: "Disk busy.", details: null } }) as never,
      );
      emitMock({ type: "invalidated", scope: "mods" });
      await waitFor(() => expect(commands.modDetail).toHaveBeenCalledTimes(2));
      await new Promise((r) => setTimeout(r, 0));
      // The toast from call() reports the failure; the panel keeps what it showed.
      expect(screen.getByRole("heading", { name: "Hello" })).toBeTruthy();
      expect(screen.queryByText("Disk busy.")).toBeNull();
    } finally {
      vi.unstubAllEnvs();
    }
  });

  it("keeps unsaved option edits when a refetch returns the same config in another key order", async () => {
    vi.stubEnv("VITE_MOCK", "1");
    try {
      // The backend builds saved_config from a HashMap, so key order can differ between fetches.
      vi.mocked(commands.modDetail).mockImplementation(() => ok(detail({ saved_config: { fast: false, extra: 1 } })));
      const user = userEvent.setup();
      renderPanel();
      await screen.findByRole("heading", { name: "Hello" });
      await user.click(screen.getByRole("tab", { name: "Options" }));
      const toggle = await screen.findByRole("switch", { name: "Fast mode" });
      await user.click(toggle);
      expect((toggle as HTMLInputElement).checked).toBe(true);
      vi.mocked(commands.modDetail).mockImplementation(() => ok(detail({ saved_config: { extra: 1, fast: false } })));
      emitMock({ type: "invalidated", scope: "mods" });
      await waitFor(() => expect(commands.modDetail).toHaveBeenCalledTimes(2));
      await new Promise((r) => setTimeout(r, 0));
      expect((screen.getByRole("switch", { name: "Fast mode" }) as HTMLInputElement).checked).toBe(true);
    } finally {
      vi.unstubAllEnvs();
    }
  });

  it("a failed patch load shows an error with Retry", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.modPatchesGet).mockImplementationOnce(() =>
      Promise.resolve({ status: "error" as const, error: { kind: "io" as const, message: "Disk failed.", details: null } }),
    );
    renderPanel();
    await screen.findByRole("heading", { name: "Hello" });
    await user.click(screen.getByRole("tab", { name: "Patches" }));
    expect(await screen.findByText("Disk failed.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("Targeting")).toBeTruthy();
  });
});

describe("asset-only mods", () => {
  const assetsSummary = mod("soundswap", { name: "SoundSwap", kind: "assets", authors: ["Unknown Author"] });
  const files = (marks: (boolean | null)[]) =>
    ["assets/sounds/garand1.wav", "assets/sounds/new_shot.wav", "assets/sprites/weapons/top_garand.png"].map((path, i) => ({
      path,
      overrides_vanilla: marks[i],
    }));

  it("assets_only_badge_and_file_list", async () => {
    const status = { patches: 1, broken: 0, conflicts: 0, updateAvailable: false };
    expect(rowBadges(status, true, "assets").map((b) => b.text)).toEqual(["Assets only"]);
    expect(rowBadges(status, false, "assets").map((b) => b.text)).toEqual(["Assets only"]);
    expect(rowBadges(status, true).map((b) => b.text)).toEqual(["1 patch"]);

    vi.mocked(commands.modDetail).mockImplementation(() =>
      ok(detail({ summary: assetsSummary, manifest: { id: "soundswap", name: "SoundSwap", version: "1.0.0" }, readme_md: null, changelog_md: null, config_schema: null, asset_files: files([true, false, true]) })),
    );
    renderWithTooltips(DetailPanel, { mod: assetsSummary, canMutate: true });

    const section = await screen.findByRole("region", { name: "Files" });
    expect(screen.getByText("Assets only")).toBeTruthy();
    expect(screen.queryByText(/^Version /)).toBeNull();
    expect(screen.queryByText("Installed versions")).toBeNull();
    expect(within(section).getByText("3 files: 2 override the game, 1 is new.")).toBeTruthy();
    const sounds = within(section).getByRole("list", { name: "Files in sounds" });
    const rows = within(sounds).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent?.replace(/\s+/g, " ").trim())).toEqual(["garand1.wav Overrides", "new_shot.wav Adds"]);
    expect(within(section).getByRole("list", { name: "Files in sprites/weapons" })).toBeTruthy();
  });

  it("shows no markers until the game files are read", async () => {
    vi.mocked(commands.modDetail).mockImplementation(() =>
      ok(detail({ summary: assetsSummary, readme_md: null, changelog_md: null, config_schema: null, asset_files: files([null, null, null]) })),
    );
    renderWithTooltips(DetailPanel, { mod: assetsSummary, canMutate: true });
    const section = await screen.findByRole("region", { name: "Files" });
    expect(within(section).getByText("3 files.")).toBeTruthy();
    expect(within(section).getByText(/shows once the game files are read/)).toBeTruthy();
    expect(within(section).queryByText("Overrides")).toBeNull();
    expect(within(section).queryByText("Adds")).toBeNull();
  });
});

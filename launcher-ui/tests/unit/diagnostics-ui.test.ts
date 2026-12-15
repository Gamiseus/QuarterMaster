import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { GameStatus, ModProfile } from "../../src/lib/bindings";
import { crash, healthReport } from "./diag-fixtures";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: string, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });
const UNKNOWN_DLL = "The winmm.dll in the game folder is not a QuarterMaster build. It was left in place.";

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    healthGet: vi.fn(),
    crashesList: vi.fn(),
    logsTail: vi.fn(),
    gameRestoreClean: vi.fn(),
    dllRepair: vi.fn(() => ok("hash")),
    overwriteClear: vi.fn(() => ok(2)),
    gameUpdateAcknowledge: vi.fn(() => ok(null)),
    crashDisableSuspect: vi.fn(() => ok(null)),
    diagnosticBundleBuild: vi.fn(),
    reveal: vi.fn(() => ok(null)),
    loadOrderGet: vi.fn(() => new Promise(() => {})),
    simulationGet: vi.fn(() => new Promise(() => {})),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { diagnostics } from "../../src/lib/stores/diagnostics.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { jobs } from "../../src/lib/stores/jobs.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { logs } from "../../src/lib/stores/logs.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import DiagnosticsScreen from "../../src/screens/diagnostics/DiagnosticsScreen.svelte";
import { renderWithTooltips } from "./harness/render";

const IDLE: GameStatus = { stage: { stage: "idle" }, profile_id: null, is_modded: false };

const profile: ModProfile = {
  id: "p1",
  name: "Default",
  created_at: "",
  updated_at: "",
  enabled_mods: ["ai-tweaks"],
  mod_priorities: {},
  separators: [],
  locked_mods: [],
};

const writeText = vi.fn(() => Promise.resolve());

afterEach(() => vi.unstubAllGlobals());

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
  toasts.items = [];
  jobs.list = [];
  game.status = IDLE;
  game.banner = null;
  app.startupDone = true;
  logs.reset();
  diagnostics.reset();
  profiles.active = structuredClone(profile);
  mods.list = { status: "ready", data: [mod("ai-tweaks", { name: "AI Tweaks" }), mod("gcore", { name: "GCore" })] };
  vi.mocked(commands.healthGet).mockImplementation(() =>
    ok({ status: "ready" as const, data: healthReport({ is_game_dir_modded: true, dll_present: true, dll_is_known: false }) }),
  );
  vi.mocked(commands.crashesList).mockImplementation(() =>
    ok([crash("c1"), crash("c2", { suspected_mod_id: "ai-tweaks", suspected_patch_name: "AI overlay", error_message: "bad target" })]),
  );
  vi.mocked(commands.logsTail).mockImplementation((source: string) =>
    ok(source === "launcher" ? ["launcher started", "settings loaded"] : [`${source} line`]),
  );
});

describe("diagnostics screen", () => {
  it("restore_integrity_shows_warning", async () => {
    vi.mocked(commands.gameRestoreClean).mockImplementation(() => err("integrity", UNKNOWN_DLL) as never);
    renderWithTooltips(DiagnosticsScreen);
    await userEvent.click(await screen.findByRole("button", { name: "Restore clean game folder" }));
    const dialog = await screen.findByRole("dialog", { name: "Restore the clean game folder?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0]).toMatchObject({ tone: "info", message: UNKNOWN_DLL });
  });

  it("bug_report_reveals_diagnostics_folder", async () => {
    vi.mocked(commands.diagnosticBundleBuild).mockImplementation(() => ok(9));
    renderWithTooltips(DiagnosticsScreen);
    await userEvent.click(screen.getByRole("button", { name: "Create bug report" }));
    await waitFor(() => expect(toasts.items[0]).toMatchObject({ tone: "progress", jobId: 9 }));
    jobs.handle({ type: "job_finished", id: 9, kind: "diagnostic_bundle", output: "C:\\data\\cache\\diagnostics\\bundle.json", error: null });
    await waitFor(() => expect(commands.reveal).toHaveBeenCalledWith("diagnostics"));
    expect(toasts.items[0]).toMatchObject({ tone: "info", message: "Bug report saved. Its folder is open." });
    expect(document.body.innerHTML).not.toContain("bundle.json");
  });

  it("disable_suspect_hidden_without_suspect", async () => {
    renderWithTooltips(DiagnosticsScreen);
    await screen.findByText("bad target");
    expect(screen.getAllByRole("button", { name: /^Disable / })).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Disable AI Tweaks in Default" })).toBeTruthy();
    expect(screen.getByText(/AI overlay/)).toBeTruthy();

    profiles.active = { ...structuredClone(profile), enabled_mods: [] };
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Disable / })).toBeNull());
    expect(screen.getByText("Disabled")).toBeTruthy();
  });

  it("a crash in an adjusted copy offers to pause its fix", async () => {
    vi.mocked(commands.crashesList).mockImplementation(() =>
      ok([
        crash("c3", {
          suspected_mod_id: "ai-tweaks",
          suspected_patch_id: "glue:ai-tweaks:main_lua:1",
          suspected_patch_name: "Adjusted copy of AI overlay",
          suspected_fix_ids: ["fx_copy"],
          suspected_adjusted_copy: true,
          error_message: "copy broke",
        }),
      ]),
    );
    renderWithTooltips(DiagnosticsScreen);
    await screen.findByText("copy broke");
    expect(screen.queryByRole("button", { name: /^Disable / })).toBeNull();
    // Not "Test without": that is the test run flow; this pauses the fix for good.
    expect(screen.queryByRole("button", { name: /^Test without/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Pause Adjusted copy of AI overlay" }));
    await waitFor(() => expect(commands.crashDisableSuspect).toHaveBeenCalledWith("c3"));
    await waitFor(() =>
      expect(toasts.items[0]).toMatchObject({ message: "Paused Adjusted copy of AI overlay. Launch the game to test without it." }),
    );
  });

  it("a crash's findings, values and stack are shown, and a weak suspect is not offered", async () => {
    vi.mocked(commands.crashesList).mockImplementation(() =>
      ok([
        crash("c4", {
          error_message: "x.lua:9: bad argument #1 to 'draw' (Drawable expected, got nil)",
          suspected_mod_id: "gcore",
          hint: "A function was given nothing (nil) where it needed a value.",
          evidence: "full",
          findings: [
            { kind: "recent_warning", confidence: "low", mod_id: "gcore", patch_id: null, patch_name: null, text: "Shortly before, the log said: gcore warned" },
          ],
          values: [{ expr: "list[n].name", scope: "expr", value_type: "string", value: "no_such", from: ["gcore: qm.toml pools.supply.add[1]"] }],
          frames: [{ file: "x.lua", line: 9, function: "draw", owner: "game", mod_id: null, patch_id: null, label: "x.lua:9", crash: true }],
          traceback: "stack traceback: x.lua:9",
        }),
        crash("c5", {
          error_message: "plain failure",
          evidence: "full",
          findings: [],
          crashing_file: "y.lua",
          crashing_line: 3,
          runtime_content: ["gcore: Lua module gcore/main, data tables (pools)"],
        }),
      ]),
    );
    renderWithTooltips(DiagnosticsScreen);
    await screen.findByText("plain failure");
    expect(screen.getByText("A function was given nothing (nil) where it needed a value.")).toBeTruthy();
    const findings = screen.getByRole("list", { name: "What the crash points at" });
    expect(within(findings).getByText("Shortly before, the log said: gcore warned")).toBeTruthy();
    expect(within(findings).getByText("low")).toBeTruthy();
    // Only a low finding names GCore: no offer to turn it off.
    expect(screen.queryByRole("button", { name: /^Disable / })).toBeNull();
    const values = screen.getByRole("list", { name: "Values where it failed" });
    expect(values.textContent).toContain('list[n].name = "no_such" (in gcore: qm.toml pools.supply.add[1])');
    const stack = screen.getByRole("list", { name: "Call stack" });
    expect(stack.textContent).toContain("x.lua:9 in draw (game)");
    expect(
      screen.getByText(
        "Nothing ties this crash to a mod. It failed in y.lua:3, which may be where bad content showed up rather than where it came from.",
      ),
    ).toBeTruthy();
    const content = screen.getByRole("list", { name: "What mods gave the game besides patches" });
    expect(content.textContent).toBe("gcore: Lua module gcore/main, data tables (pools)");
  });

  it("disable_suspect_runs_through_while_changing", async () => {
    const spy = vi.spyOn(loadOrder, "whileChanging");
    renderWithTooltips(DiagnosticsScreen);
    await userEvent.click(await screen.findByRole("button", { name: "Disable AI Tweaks in Default" }));
    await waitFor(() => expect(commands.crashDisableSuspect).toHaveBeenCalledWith("c2"));
    expect(spy).toHaveBeenCalledTimes(1);
    spy.mockRestore();
  });

  it("copy_copies_active_tab", async () => {
    renderWithTooltips(DiagnosticsScreen);
    await screen.findByText("runtime line");
    await userEvent.click(screen.getByRole("tab", { name: "Launcher" }));
    await screen.findByText("settings loaded");
    await userEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(writeText).toHaveBeenCalledWith("launcher started\nsettings loaded");
    expect(toasts.items.at(-1)).toMatchObject({ tone: "info", message: "Log copied." });
  });

  it("empty crash list", async () => {
    vi.mocked(commands.crashesList).mockImplementation(() => ok([]));
    renderWithTooltips(DiagnosticsScreen);
    expect(await screen.findByText("No crashes recorded.")).toBeTruthy();
  });

  it("repair asks first and is offered only for a known, mismatched DLL", async () => {
    vi.mocked(commands.healthGet).mockImplementation(() =>
      ok({ status: "ready" as const, data: healthReport({ dll_present: true, dll_is_known: true, dll_matches_build: false }) }),
    );
    renderWithTooltips(DiagnosticsScreen);
    const repair = await screen.findByRole("button", { name: "Repair game hook" });
    await waitFor(() => expect(repair.hasAttribute("disabled")).toBe(false));
    await userEvent.click(repair);
    const dialog = await screen.findByRole("dialog", { name: "Repair the game hook?" });
    expect(commands.dllRepair).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Repair" }));
    await waitFor(() => expect(commands.dllRepair).toHaveBeenCalledTimes(1));
  });

  it("log_filter_hides_non_matching_as_text", async () => {
    vi.mocked(commands.logsTail).mockImplementation(() => ok(["alpha <b>bold</b>", "beta", "ALPHA again"]));
    renderWithTooltips(DiagnosticsScreen);
    const view = await screen.findByRole("log", { name: "Log lines" });
    await screen.findByText("beta");
    await userEvent.type(screen.getByRole("textbox", { name: "Filter log lines" }), "<b>");
    await waitFor(() => expect(within(view).queryByText("beta")).toBeNull());
    // The markup in the line stays text: one mark holding "<b>", no b element.
    const marks = view.querySelectorAll("mark");
    expect([...marks].map((m) => m.textContent)).toEqual(["<b>"]);
    expect(view.querySelector("b")).toBeNull();
    expect(view.textContent).toContain("alpha <b>bold</b>");

    await userEvent.clear(screen.getByRole("textbox", { name: "Filter log lines" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Filter log lines" }), "alpha");
    await waitFor(() => expect(view.querySelectorAll(".line")).toHaveLength(2));
    expect([...view.querySelectorAll("mark")].map((m) => m.textContent)).toEqual(["alpha", "ALPHA"]);

    await userEvent.clear(screen.getByRole("textbox", { name: "Filter log lines" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Filter log lines" }), "zzz");
    expect(await within(view).findByText("No lines match the filter.")).toBeTruthy();
  });

  it("pause_stops_autoscroll_and_counts_new_lines", async () => {
    renderWithTooltips(DiagnosticsScreen);
    const view = await screen.findByRole("log", { name: "Log lines" });
    await screen.findByText("runtime line");
    // Let the first scroll to the bottom finish before faking a tall log.
    await new Promise((r) => setTimeout(r, 0));
    Object.defineProperty(view, "scrollHeight", { configurable: true, get: () => 500 });
    view.scrollTop = 0;

    const pause = screen.getByRole("button", { name: "Pause" });
    await userEvent.click(pause);
    expect(pause.getAttribute("aria-pressed")).toBe("true");
    logs.handle({ type: "log_line", source: "runtime", line: "live 1" });
    logs.handle({ type: "log_line", source: "runtime", line: "live 2" });
    await screen.findByText("live 2");
    expect(view.scrollTop).toBe(0);
    const pill = await screen.findByRole("button", { name: "2 new lines" });

    await userEvent.click(pill);
    await waitFor(() => expect(view.scrollTop).toBe(500));
    expect(pause.getAttribute("aria-pressed")).toBe("false");
    expect(screen.queryByRole("button", { name: /new line/ })).toBeNull();
  });

  it("clear_overwrite_asks_first", async () => {
    vi.mocked(commands.healthGet).mockImplementation(() =>
      ok({ status: "ready" as const, data: healthReport({ overwrite_files: ["saves/a.dat", "saves/b.dat"] }) }),
    );
    renderWithTooltips(DiagnosticsScreen);
    await userEvent.click(await screen.findByRole("button", { name: "Clear overwrite folder" }));
    const dialog = await screen.findByRole("dialog", { name: "Clear the overwrite folder?" });
    const list = within(dialog).getByRole("list", { name: "Files to delete" });
    expect(within(list).getByText("saves/a.dat")).toBeTruthy();
    expect(commands.overwriteClear).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Clear" }));
    await waitFor(() => expect(commands.overwriteClear).toHaveBeenCalledTimes(1));
    expect(toasts.items.at(-1)).toMatchObject({ tone: "info", message: "Removed 2 overwrite files." });
  });

  it("clear_overwrite_disabled_while_the_game_runs", async () => {
    vi.mocked(commands.healthGet).mockImplementation(() =>
      ok({ status: "ready" as const, data: healthReport({ overwrite_files: ["saves/a.dat"] }) }),
    );
    game.status = { stage: { stage: "running", pid: 7 }, profile_id: "p1", is_modded: true } as GameStatus;
    renderWithTooltips(DiagnosticsScreen);
    const clear = await screen.findByRole("button", { name: "Clear overwrite folder" });
    expect(clear.hasAttribute("disabled")).toBe(true);
  });

  it("mark_as_checked_acknowledges_the_update", async () => {
    vi.mocked(commands.healthGet).mockImplementation(() =>
      ok({
        status: "ready" as const,
        data: healthReport({ game_update_detected: { previous_sha256: "a", current_sha256: "b" } }),
      }),
    );
    renderWithTooltips(DiagnosticsScreen);
    await userEvent.click(await screen.findByRole("button", { name: "Mark as checked" }));
    await waitFor(() => expect(commands.gameUpdateAcknowledge).toHaveBeenCalledTimes(1));
    expect(toasts.items.at(-1)).toMatchObject({ tone: "info", message: "The game update is marked as checked." });
  });
});

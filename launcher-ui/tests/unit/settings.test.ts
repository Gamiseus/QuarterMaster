import { describe, expect, it } from "vitest";
import type { DetectedPaths, SettingsView } from "../../src/lib/bindings";
import { clampBackups, normalizeTheme, pathsPatch } from "../../src/lib/settings/form";
import { settingsView } from "./settings-fixtures";

const detected = (overrides: Partial<DetectedPaths> = {}): DetectedPaths => ({
  game_exe_path: "C:\\Games\\Mud and Blood\\mnb.exe",
  save_dir_path: "C:\\Users\\me\\AppData\\Roaming\\mnb",
  workspace_mods_dir: null,
  library_dir_path: "C:\\QuarterMaster\\library",
  is_steam: true,
  game_version: "3.0.0",
  ...overrides,
});

describe("settings form", () => {
  it("normalize_theme_maps_legacy_to_system", () => {
    expect(normalizeTheme("dark")).toBe("dark");
    expect(normalizeTheme("light")).toBe("light");
    expect(normalizeTheme("system")).toBe("system");
    expect(normalizeTheme("Dark")).toBe("system");
    expect(normalizeTheme("military")).toBe("system");
    expect(normalizeTheme("graphite")).toBe("graphite");
    expect(normalizeTheme("black")).toBe("black");
    expect(normalizeTheme("")).toBe("system");
  });

  it("clamp_backups", () => {
    expect(clampBackups(0)).toBe(1);
    expect(clampBackups(-4)).toBe(1);
    expect(clampBackups(7)).toBe(7);
    expect(clampBackups(7.6)).toBe(8);
    expect(clampBackups(250)).toBe(100);
    expect(clampBackups(Number.NaN)).toBe(1);
  });

  it("paths_patch_only_changed_non_null", () => {
    const current: SettingsView = settingsView({ game_exe_path: "C:\\Games\\Mud and Blood\\mnb.exe", save_dir_path: null });
    expect(pathsPatch(detected(), current)).toEqual({ save_dir_path: "C:\\Users\\me\\AppData\\Roaming\\mnb" });
    expect(pathsPatch(detected({ game_exe_path: null, save_dir_path: null }), current)).toEqual({});
    expect(pathsPatch(detected({ workspace_mods_dir: "D:\\Mods" }), current)).toMatchObject({ workspace_mods_dir: "D:\\Mods" });
  });
});

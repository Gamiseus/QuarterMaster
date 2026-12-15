import { describe, expect, it } from "vitest";
import type { ArchiveModCandidate } from "../../src/lib/bindings";
import { buildRequests, choicesFor, type Choice } from "../../src/lib/install/plan";

function candidate(id: string, version: string, installed: string | null = null): ArchiveModCandidate {
  return {
    manifest: { id, name: id, version },
    relative_folder: id,
    already_installed_version: installed,
    all_installed_versions: installed ? [installed] : [],
  };
}

describe("install plan", () => {
  it("offers no choice for a mod that is not installed", () => {
    expect(choicesFor(candidate("a", "1.0.0"))).toEqual([]);
  });

  it("same_version_offers_only_reinstall", () => {
    const items = choicesFor(candidate("a", "1.0.0", "1.0.0"));
    expect(items.map((i) => [i.value, i.label])).toEqual([["upgrade", "Reinstall"]]);
  });

  it("build_requests_groups_by_choice", () => {
    const selected = new Map<string, Choice | null>([
      ["fresh", null],
      ["up", "upgrade"],
      ["side1", "install_alongside"],
      ["side2", "install_alongside"],
    ]);
    const reqs = buildRequests("C:\\Mods\\pack.zip", false, selected);
    // New mods share the upgrade request: a policy only matters for an installed mod.
    expect(reqs).toEqual([
      { path: "C:\\Mods\\pack.zip", allow_unmanaged: false, selected_mod_ids: ["fresh", "up"], conflict_policy: "upgrade" },
      {
        path: "C:\\Mods\\pack.zip",
        allow_unmanaged: false,
        selected_mod_ids: ["side1", "side2"],
        conflict_policy: "install_alongside",
      },
    ]);
  });

  it("builds one request without a policy when no mod is installed, and none when nothing is selected", () => {
    expect(buildRequests("p", true, new Map([["a", null]]))).toEqual([
      { path: "p", allow_unmanaged: true, selected_mod_ids: ["a"], conflict_policy: null },
    ]);
    expect(buildRequests("p", false, new Map())).toEqual([]);
  });
});

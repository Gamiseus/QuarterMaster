import type { ModSummary } from "../../src/lib/bindings";

/** Minimal ModSummary for tests; name defaults to the id. */
export function mod(id: string, overrides: Partial<ModSummary> = {}): ModSummary {
  return {
    id,
    name: id,
    version: "1.0.0",
    authors: [],
    category: null,
    enabled: true,
    patch_count: 0,
    installed_versions: ["1.0.0"],
    is_workspace_linked: false,
    has_config: false,
    load_priority: 0,
    kind: "managed",
    faction: null,
    ...overrides,
  };
}

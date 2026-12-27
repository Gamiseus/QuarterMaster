import { expect, it } from "vitest";
import { optionDrafts } from "../../src/lib/stores/optiondrafts.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";

const use = (id: string) => {
  profiles.list = [{ id, name: id, description: "", enabled_count: 0, is_active: true, linked_save_profile_id: "", updated_at: "", is_builtin: false }];
};

it("keeps unsaved options per profile and mod until they are saved", () => {
  use("a");
  optionDrafts.set("mod", { size: 3 });
  expect(optionDrafts.has("other")).toBe(false);
  use("b");
  expect(optionDrafts.get("mod")).toEqual({});
  use("a");
  expect(optionDrafts.get("mod")).toEqual({ size: 3 });
  optionDrafts.set("mod", {});
  expect(optionDrafts.has("mod")).toBe(false);
});

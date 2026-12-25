import { expect, it, vi } from "vitest";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    engineFieldEdits: vi.fn((text: string) => ok(`${text}b = 2\n`)),
    engineCheck: vi.fn(() => ok({ diagnostics: [], lua_checked: true })),
  },
}));

import { engine } from "../../src/lib/stores/engine.svelte";

it("a change from the Inspector keeps what is typed into the file meanwhile", async () => {
  engine.target = { kind: "workspace", folder: "mod" };
  engine.files = [{ path: "qm.toml", text: "a = 1\n", savedText: "a = 1\n", hash: "", crlf: false, bom: false, readOnly: false, problems: [], luaChecked: true, changedOnDisk: false, past: [], future: [] }];
  let typed = false;
  await engine.change([
    {
      path: "qm.toml",
      changes: async () => {
        if (!typed) engine.edit("qm.toml", "a = 1\nc = 3\n");
        typed = true;
        return [];
      },
    },
  ]);
  expect(engine.files[0].text).toBe("a = 1\nc = 3\nb = 2\n");
});

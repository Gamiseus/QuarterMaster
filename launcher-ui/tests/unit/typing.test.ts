import { expect, it, vi } from "vitest";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    engineFieldEdits: vi.fn((text: string) => ok(`${text}b = 2\n`)),
    engineCheck: vi.fn(() => ok({ diagnostics: [], lua_checked: true })),
  },
}));

import { commands } from "../../src/lib/bindings";
import { engine } from "../../src/lib/stores/engine.svelte";

it("a change from the Inspector keeps what is typed into the file meanwhile", async () => {
  engine.target = { kind: "workspace", folder: "mod" };
  engine.files = [{ path: "qm.toml", text: "a = 1\n", savedText: "a = 1\n", hash: "", crlf: false, bom: false, readOnly: false, problems: [], luaChecked: true, changedOnDisk: false, past: [], future: [], steps: 0 }];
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

const file = (path: string, text: string) => ({ path, text, savedText: text, hash: "", crlf: false, bom: false, readOnly: false, problems: [], luaChecked: true, changedOnDisk: false, past: [], future: [], steps: 0 });
const texts = () => engine.files.map((f) => f.text).join(" ");

it("undo and redo take a change to several files as one, whichever is in front", async () => {
  engine.files = [file("a.lua", "a"), file("b.lua", "b"), file("c.lua", "c")];
  engine.view = "files";
  engine.active = "b.lua";
  await engine.put([{ path: "a.lua", text: "A" }, { path: "b.lua", text: "B" }, { path: "c.lua", text: "C" }]);
  expect(texts()).toBe("A B C");
  engine.undo();
  expect(texts()).toBe("a b c");
  engine.redo();
  expect(texts()).toBe("A B C");
});

it("undo of what was typed after a change to several files leaves that change whole", async () => {
  engine.files = [file("a.lua", "a"), file("b.lua", "b")];
  engine.active = "b.lua";
  await engine.put([{ path: "a.lua", text: "A" }, { path: "b.lua", text: "B" }]);
  engine.edit("b.lua", "B1");
  engine.undo();
  expect(texts()).toBe("A B");
  engine.undo();
  expect(texts()).toBe("a b");
});

it("undo leaves an older edit alone when another file of the change was closed", async () => {
  engine.files = [file("a.lua", "a"), file("b.lua", "b")];
  engine.active = "a.lua";
  engine.edit("a.lua", "a1");
  await engine.put([{ path: "b.lua", text: "B" }, { path: "a.lua", text: "a2" }]);
  engine.close("b.lua");
  engine.undo();
  expect(texts()).toBe("a1");
});

it("a new thing without edits is written with all it starts with", async () => {
  engine.files = [file("qm.toml", "a = 1\n")];
  const first = [{ key: ["name"], value: "Farm" }];
  await engine.setFields("qm.toml", async () => ({ key: ["map_types", "farm"], first }), []);
  expect(vi.mocked(commands.engineFieldEdits).mock.lastCall?.[1]).toEqual([{ thing: ["map_types", "farm"], edits: first }]);
});

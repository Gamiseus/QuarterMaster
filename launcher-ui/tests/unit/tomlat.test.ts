import { expect, it } from "vitest";
import { fieldAt, placeAt } from "../../src/lib/engine/tomlat";

const at = (text: string) => placeAt(text.replace("|", ""), text.indexOf("|"));

it("finds the key a value belongs to, also in a table on one line and in a list", () => {
  expect(at('[[weapons]]\nbased_on = "m|"')).toEqual({ path: ["weapons"], key: "based_on", value: { text: "m", from: 12, quoted: true } });
  expect(at("[buffs.rage]\nstats = { a = 1, dam|")).toMatchObject({ path: ["buffs", "rage", "stats"], key: "dam", value: null });
  expect(at('[sound_lines.x]\nreplaces = ["contact", "ma|"]')).toMatchObject({ key: "replaces", value: { text: "ma", quoted: true } });
  expect(at("a = { b = [1, 2], c = |")).toMatchObject({ path: ["a"], key: "c", value: { text: "" } });
  expect(at('where = { modes = ["classic", "ca|"] }')).toMatchObject({ path: ["where"], key: "modes", value: { text: "ca", from: 31, quoted: true } });
  expect(at('[sound_lines.x]\nreplaces = [\n  "contact", # one\n  "ma|",\n]')).toMatchObject({ key: "replaces", value: { text: "ma", from: 3, quoted: true } });
  expect(at('x = "#" # y = |')).toBeNull();
});

it("knows a key of a list's entry by the table's name alone", () => {
  expect(fieldAt("qm.toml", ["weapons"], "based_on")?.key).toBe("based_on");
  expect(fieldAt("qm.toml", ["sound_lines", "mine"], "replaces")?.kind).toBe("strings");
  expect(fieldAt("qm.toml", ["weapons"], "nonsense")).toBeNull();
});

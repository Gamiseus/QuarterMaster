import { describe, expect, it } from "vitest";
import type { ConfigOptionDef, ModConfigSchema } from "../../src/lib/bindings";
import { buildForm, diffValues, fieldsUnder, isShown, selectValue } from "../../src/lib/modlist/config-form";

function opt(id: string, overrides: Partial<ConfigOptionDef> = {}): ConfigOptionDef {
  return {
    id,
    label: id,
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
    ...overrides,
  };
}

const schema = (options: ConfigOptionDef[]): ModConfigSchema => ({ mod_id: "m", name: "M", options, modes: [], pages: [], keybinds: [] });

describe("buildForm", () => {

  it("maps known types and prefers saved values over defaults", () => {
    const fields = buildForm(
      schema([
        opt("flag", { label: "Flag", default: false }),
        opt("speed", { option_type: "slider", default: 1, min: 0, max: 5, step: 0.5 }),
        opt("mode", { option_type: "cycle", default: "easy", options: ["easy", "hard"], labels: ["Easy", "Hard"] }),
        opt("name", { option_type: "cycle", default: "Bob", options: [] }),
      ]),
      { flag: true, speed: 3 },
    );
    expect(fields.map((f) => [f.key, f.kind, f.value])).toEqual([
      ["flag", "bool", true],
      ["speed", "number", 3],
      ["mode", "select", "easy"],
      ["name", "string", "Bob"],
    ]);
    expect(fields[0].label).toBe("Flag");
    expect(fields[1]).toMatchObject({ min: 0, max: 5, step: 0.5 });
    expect(fields[2].options).toEqual(["easy", "hard"]);
    expect(fields[2].labels).toEqual(["Easy", "Hard"]);
  });

});

describe("diffValues", () => {
  it("diff_values_skips_readonly_and_unchanged", () => {
    const fields = buildForm(
      schema([
        opt("flag", { default: false }),
        opt("speed", { option_type: "slider", default: 1 }),
        opt("odd", { option_type: "button" as ConfigOptionDef["option_type"], default: "x" }),
      ]),
      { flag: false, speed: 1 },
    );
    const original = { flag: false, speed: 1, odd: "x" };
    fields[0].value = true;
    fields[2].value = "changed";
    expect(diffValues(fields, original)).toEqual({ flag: true });
  });

  it("clamps number values as a backstop", () => {
    const fields = buildForm(schema([opt("s", { option_type: "slider", default: 1, min: 0, max: 2 })]), {});
    fields[0].value = 9;
    expect(diffValues(fields, { s: 1 })).toEqual({ s: 2 });
  });

});

describe("selectValue", () => {
  it("keeps the option's original type", () => {
    const [field] = buildForm(schema([opt("lvl", { option_type: "cycle", default: 1, options: [1, 2, 3] })]), {});
    expect(field.options).toEqual(["1", "2", "3"]);
    expect(selectValue(field, "2")).toBe(2);
  });

});

describe("submenus and show_if", () => {
  const keys = (fs: { key: string }[]) => fs.map((f) => f.key);

  it("show_if follows the current values, and true also matches 1", () => {
    const fields = buildForm(
      schema([
        opt("fine", { default: false }),
        opt("detail", { default: true, show_if: { option_id: "fine", equals: [true] } }),
        opt("event", { option_type: "cycle", default: "Auto", options: ["Auto", "Halloween"] }),
        opt("zombies", { default: true, show_if: { option_id: "event", equals: ["Halloween"] } }),
      ]),
      {},
    );
    expect(keys(fieldsUnder(fields, null))).toEqual(["fine", "event"]);
    fields[0].value = true;
    fields[2].value = "Halloween";
    expect(keys(fieldsUnder(fields, null))).toEqual(["fine", "detail", "event", "zombies"]);
    fields[0].value = 1;
    expect(isShown(fields[1], fields)).toBe(true);
    fields[0].value = 0;
    expect(isShown(fields[1], fields)).toBe(false);
  });

});

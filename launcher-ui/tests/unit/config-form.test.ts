import { describe, expect, it } from "vitest";
import type { ConfigOptionDef, ModConfigSchema } from "../../src/lib/bindings";
import { buildForm, clampNumber, diffValues, fieldsUnder, isLocked, isShown, selectValue } from "../../src/lib/modlist/config-form";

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
  it("unknown_option_type_is_read_only", () => {
    const fields = buildForm(
      schema([opt("odd", { option_type: "colour_picker" as ConfigOptionDef["option_type"], default: "red" })]),
      {},
    );
    expect(fields).toHaveLength(1);
    expect(fields[0].kind).toBe("readonly");
    expect(fields[0].value).toBe("red");
  });

  it("missing default with no saved value is read only", () => {
    const fields = buildForm(schema([opt("a", { option_type: "slider", default: null })]), {});
    expect(fields[0].kind).toBe("readonly");
    expect(fields[0].value).toBeNull();
  });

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

  it("a value of the wrong type is read only", () => {
    const fields = buildForm(schema([opt("flag", { default: false })]), { flag: "yes" });
    expect(fields[0].kind).toBe("readonly");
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

  it("an unedited saved value outside the range is not a change", () => {
    const fields = buildForm(schema([opt("s", { option_type: "slider", default: 1, min: 0, max: 100 })]), { s: 150 });
    expect(fields[0].value).toBe(150);
    expect(diffValues(fields, { s: 150 })).toEqual({});
    fields[0].value = 120;
    expect(diffValues(fields, { s: 150 })).toEqual({ s: 100 });
  });

  it("includes a changed field the original never saved", () => {
    const fields = buildForm(schema([opt("speed", { option_type: "slider", default: 1 })]), {});
    fields[0].value = 2;
    expect(diffValues(fields, {})).toEqual({ speed: 2 });
  });
});

describe("selectValue", () => {
  it("keeps the option's original type", () => {
    const [field] = buildForm(schema([opt("lvl", { option_type: "cycle", default: 1, options: [1, 2, 3] })]), {});
    expect(field.options).toEqual(["1", "2", "3"]);
    expect(selectValue(field, "2")).toBe(2);
  });

  it("maps back by index so mixed-type options keep their types", () => {
    const [field] = buildForm(schema([opt("fps", { option_type: "cycle", default: 1, options: [1, "auto"] })]), {});
    expect(field.kind).toBe("select");
    expect(field.options).toEqual(["1", "auto"]);
    expect(selectValue(field, "auto")).toBe("auto");
    expect(selectValue(field, "1")).toBe(1);
  });
});

describe("clampNumber", () => {
  it("clamps to the field's min and max", () => {
    const [field] = buildForm(schema([opt("s", { option_type: "slider", default: 1, min: 0.5, max: 2 })]), {});
    expect(clampNumber(field, 5)).toBe(2);
    expect(clampNumber(field, -1)).toBe(0.5);
    expect(clampNumber(field, 1.5)).toBe(1.5);
  });

  it("leaves unbounded fields alone", () => {
    const [field] = buildForm(schema([opt("s", { option_type: "slider", default: 1 })]), {});
    expect(clampNumber(field, 1000)).toBe(1000);
  });
});

describe("submenus and show_if", () => {
  const keys = (fs: { key: string }[]) => fs.map((f) => f.key);

  it("a separator is a heading and holds no value", () => {
    const fields = buildForm(schema([opt("head", { option_type: "separator", default: true }), opt("a")]), { head: true });
    expect(fields[0]).toMatchObject({ kind: "heading", value: null });
    expect(diffValues(fields, {})).toEqual({ a: false });
  });

  it("a submenu is a group holding the options that name it, and no value", () => {
    const fields = buildForm(
      schema([
        opt("speed", { default: true }),
        opt("advanced", { option_type: "submenu", default: null }),
        opt("flag", { default: false, submenu: "advanced" }),
        opt("inner", { option_type: "submenu", default: null, submenu: "advanced" }),
        opt("deep", { default: true, submenu: "inner" }),
      ]),
      { advanced: true },
    );
    expect(fields[1]).toMatchObject({ kind: "group", value: null });
    expect(keys(fieldsUnder(fields, null))).toEqual(["speed", "advanced"]);
    expect(keys(fieldsUnder(fields, "advanced"))).toEqual(["flag", "inner"]);
    expect(keys(fieldsUnder(fields, "inner"))).toEqual(["deep"]);
    // A group never counts as a change, even with a value once saved under its id.
    expect(diffValues(fields, {})).toEqual({ speed: true, flag: false, deep: true });
  });

  it("a parent that is no group counts as the top level", () => {
    const fields = buildForm(
      schema([opt("a", { default: true }), opt("b", { default: true, submenu: "a" }), opt("c", { default: true, submenu: "gone" })]),
      {},
    );
    expect(keys(fieldsUnder(fields, null))).toEqual(["a", "b", "c"]);
  });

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

  it("text options are text fields, and locked rows follow locked and locked_if", () => {
    const fields = buildForm(
      schema([
        opt("mode", { option_type: "cycle", default: "Easy", options: ["Easy", "Custom"] }),
        opt("count", { option_type: "cycle", default: 1, options: [1, 2], locked_if: { option_id: "mode", equals: ["Easy"] } }),
        opt("shown", { locked: true }),
        opt("name", { option_type: "text", default: "", max_length: 20, placeholder: "A name" }),
      ]),
      {},
    );
    expect(fields[3].kind).toBe("string");
    expect(fields[3].maxLength).toBe(20);
    expect(fields[3].placeholder).toBe("A name");
    expect(isLocked(fields[1], fields)).toBe(true);
    expect(isLocked(fields[2], fields)).toBe(true);
    expect(isLocked(fields[3], fields)).toBe(false);
    fields[0].value = "Custom";
    expect(isLocked(fields[1], fields)).toBe(false);
  });
});

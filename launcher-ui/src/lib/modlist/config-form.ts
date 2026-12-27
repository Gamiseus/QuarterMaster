import type { ConfigOptionDef, ConfigValue, ModConfigSchema } from "../bindings";

/** `group` is a submenu: a heading over the fields whose `parent` names it. It holds no value.
 * `heading` is a separator: its label over the fields after it. */
export type FieldKind = "bool" | "number" | "string" | "select" | "readonly" | "group" | "heading";

export type FieldModel = {
  key: string;
  label: string;
  kind: FieldKind;
  value: ConfigValue | null;
  /** Select choices as strings; `selectValue` maps one back to its typed value. */
  options?: string[];
  /** Display text per option, parallel to `options`. */
  labels?: string[];
  /** The schema's typed option values, parallel to `options`. */
  choices?: ConfigValue[];
  description?: string;
  min?: number;
  max?: number;
  step?: number;
  /** The key of the group (submenu) this field is shown under; none for the top level. */
  parent?: string;
  /** Shown only while the field `key` holds one of `equals`. */
  showIf?: { key: string; equals: ConfigValue[] };
  /** Shown but not changed: always, or while `lockedIf` holds. */
  locked?: boolean;
  lockedIf?: { key: string; equals: ConfigValue[] };
  /** For a text field: the most characters it takes, and its grey text while empty. */
  maxLength?: number;
  placeholder?: string;
};

function kindOf(def: ConfigOptionDef, value: ConfigValue): FieldKind {
  switch (def.option_type) {
    case "checkbox":
      return typeof value === "boolean" ? "bool" : "readonly";
    case "slider":
      return typeof value === "number" ? "number" : "readonly";
    case "text":
      return typeof value === "string" ? "string" : "readonly";
    case "cycle":
      if (def.options.length > 0) return def.options.some((o) => o === value) ? "select" : "readonly";
      if (typeof value === "string") return "string";
      return typeof value === "number" ? "number" : "readonly";
    default:
      return "readonly";
  }
}

/** One field per schema option. Unknown types, type mismatches and options with no value are read only. */
export function buildForm(schema: ModConfigSchema, saved: Partial<Record<string, ConfigValue>>): FieldModel[] {
  return schema.options.map((def) => {
    const group = def.option_type === "submenu";
    const heading = def.option_type === "separator";
    const value = group || heading ? null : (saved[def.id] ?? def.default ?? null);
    const field: FieldModel = {
      key: def.id,
      label: def.label || def.id,
      kind: group ? "group" : heading ? "heading" : value === null ? "readonly" : kindOf(def, value),
      value,
    };
    if (def.description) field.description = def.description;
    if (def.submenu) field.parent = def.submenu;
    if (def.show_if) field.showIf = { key: def.show_if.option_id, equals: [...def.show_if.equals] };
    if (def.locked) field.locked = true;
    if (def.locked_if) field.lockedIf = { key: def.locked_if.option_id, equals: [...def.locked_if.equals] };
    if (def.option_type === "text") {
      field.maxLength = def.max_length ?? 32;
      if (def.placeholder) field.placeholder = def.placeholder;
    }
    if (field.kind === "select") {
      field.options = def.options.map(String);
      field.choices = [...def.options];
      field.labels = def.options.map((o, i) => def.labels[i] || String(o));
    }
    if (field.kind === "number") {
      if (def.min !== null) field.min = def.min;
      if (def.max !== null) field.max = def.max;
      if (def.step !== null) field.step = def.step;
    }
    return field;
  });
}

/** Changed, editable fields only; unedited fields are omitted. Outgoing numbers are clamped. */
export function diffValues(
  fields: FieldModel[],
  original: Partial<Record<string, ConfigValue>>,
): Record<string, ConfigValue> {
  const out: Record<string, ConfigValue> = {};
  for (const f of fields) {
    if (f.kind === "readonly" || f.value === null || original[f.key] === f.value) continue;
    out[f.key] = f.kind === "number" && typeof f.value === "number" ? clampNumber(f, f.value) : f.value;
  }
  return out;
}

/** The schema's typed value for a select choice, found by its index in `options`. */
export function selectValue(field: FieldModel, option: string): ConfigValue {
  const i = field.options?.indexOf(option) ?? -1;
  return i >= 0 && field.choices && i < field.choices.length ? field.choices[i] : option;
}

/** Clamps a number field's input to its min and max. */
export function clampNumber(field: FieldModel, n: number): number {
  let out = n;
  if (field.min !== undefined) out = Math.max(field.min, out);
  if (field.max !== undefined) out = Math.min(field.max, out);
  return out;
}

/** Equal values; a switch's `true`/`false` also matches `1`/`0`, as in the game. */
export function sameValue(a: ConfigValue | null, b: ConfigValue | null): boolean {
  if (a === b) return true;
  if (typeof a === "boolean" && typeof b === "number") return (a ? 1 : 0) === b;
  if (typeof b === "boolean" && typeof a === "number") return (b ? 1 : 0) === a;
  return false;
}

function ruleHolds(rule: { key: string; equals: ConfigValue[] }, fields: FieldModel[]): boolean {
  const target = fields.find((f) => f.key === rule.key);
  const value = target ? target.value : null;
  return rule.equals.some((v) => sameValue(value, v));
}

/** Whether a field's `showIf` lets it show, from the current values of `fields`. */
export function isShown(field: FieldModel, fields: FieldModel[]): boolean {
  if (!field.showIf || field.showIf.equals.length === 0) return true;
  return ruleHolds(field.showIf, fields);
}

/** Whether a field is locked: always, or while its `lockedIf` holds. */
export function isLocked(field: FieldModel, fields: FieldModel[]): boolean {
  if (field.locked) return true;
  return !!field.lockedIf && field.lockedIf.equals.length > 0 && ruleHolds(field.lockedIf, fields);
}

/** The shown fields directly under a group, or at the top level for `null`. A `parent` that
 * names no group counts as the top level. */
export function fieldsUnder(fields: FieldModel[], parent: string | null): FieldModel[] {
  const groups = new Set(fields.filter((f) => f.kind === "group").map((f) => f.key));
  return fields.filter((f) => {
    const p = f.parent !== undefined && f.parent !== f.key && groups.has(f.parent) ? f.parent : null;
    return p === parent && isShown(f, fields);
  });
}

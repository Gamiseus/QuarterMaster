import { beforeEach, describe, expect, it } from "vitest";
import { APPEARANCE_KEY, applyAppearance, bootAppearance } from "../../src/lib/settings/appearance";
import { BASE_TEXT, applyTextScale, clampScale, scaledSize, textScaleVars } from "../../src/lib/settings/typescale";
import tokens from "../../src/styles/tokens.css?raw";

describe("text scale", () => {
  it("scaled_size_diminishes_with_size", () => {
    // At 150% (the spec listed 27 for 20 px; the formula gives 28.07).
    expect(scaledSize(12, 1.5)).toBe(18.5);
    expect(scaledSize(14, 1.5)).toBe(21);
    expect(scaledSize(20, 1.5)).toBe(28);
    // Small text grows more, in ratio, than large text.
    expect(scaledSize(12, 1.5) / 12).toBeGreaterThan(scaledSize(32, 1.5) / 32);
    // Monotonic in both the scale and the base size.
    const sizes = [11, 12, 13, 14, 16, 20, 28];
    for (const f of sizes) {
      let prev = 0;
      for (let s = 1; s <= 1.75; s += 0.125) {
        const v = scaledSize(f, s);
        expect(v).toBeGreaterThanOrEqual(prev);
        prev = v;
      }
    }
    for (let i = 1; i < sizes.length; i++) expect(scaledSize(sizes[i], 1.75)).toBeGreaterThan(scaledSize(sizes[i - 1], 1.75));
    expect(scaledSize(14, 1)).toBe(14);
  });

  it("clamps and steps the scale", () => {
    expect(clampScale(0.5)).toBe(1);
    expect(clampScale(3)).toBe(1.75);
    expect(clampScale(1.3)).toBe(1.25);
    expect(clampScale(Number.NaN)).toBe(1);
  });

  it("the base table matches tokens.css", () => {
    for (const [name, px] of Object.entries(BASE_TEXT)) {
      expect(tokens).toMatch(new RegExp(String.raw`${name}\s*:\s*${px}px\s*;`));
    }
  });

  it("writes and removes the size tokens", () => {
    const el = document.createElement("div");
    applyTextScale(el, 1.5);
    expect(el.style.getPropertyValue("--qm-text-14")).toBe("21px");
    expect(el.style.getPropertyValue("--qm-row-h")).not.toBe("");
    applyTextScale(el, 1);
    expect(el.style.getPropertyValue("--qm-text-14")).toBe("");
    expect(textScaleVars(1)).toEqual({});
  });
});

describe("appearance", () => {
  const base = { theme: "system", color_vision: "standard", high_contrast: false, text_scale: 1 };

  beforeEach(() => {
    localStorage.clear();
    const root = document.documentElement;
    delete root.dataset.theme;
    delete root.dataset.cvd;
    delete root.dataset.contrast;
  });

  it("sets theme, colour vision, contrast and size, and caches them for boot.js", () => {
    const root = document.documentElement;
    applyAppearance({ theme: "light", color_vision: "deutan", high_contrast: true, text_scale: 1.5 });
    expect(root.dataset.theme).toBe("light");
    expect(root.dataset.cvd).toBe("deutan");
    expect(root.dataset.contrast).toBe("high");
    expect(root.style.getPropertyValue("--qm-text-12")).toBe("18.5px");
    const cached = JSON.parse(localStorage.getItem(APPEARANCE_KEY) ?? "null");
    expect(cached).toMatchObject({ theme: "light", cvd: "deutan", contrast: "high" });
    expect(cached.vars["--qm-text-12"]).toBe("18.5px");

    applyAppearance(base);
    expect(root.dataset.theme).toBeUndefined();
    expect(root.dataset.cvd).toBeUndefined();
    expect(root.dataset.contrast).toBeUndefined();
    expect(root.style.getPropertyValue("--qm-text-12")).toBe("");
  });

  it("ignores unknown values", () => {
    expect(bootAppearance({ ...base, theme: "olive", color_vision: "sepia", text_scale: 9 })).toMatchObject({
      theme: null,
      cvd: null,
    });
  });
});

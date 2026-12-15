import { describe, expect, it } from "vitest";
import tokens from "../../src/styles/tokens.css?raw";
import base from "../../src/styles/base.css?raw";
import badge from "../../src/components/ui/Badge.svelte?raw";
import cvdRaw from "../../src/styles/cvd.css?raw";
import themesRaw from "../../src/styles/themes.css?raw";
import { COLOUR_VISIONS, deltaE2000, lightness, simulate, type ColourVision } from "../../src/lib/settings/cvd";

// A Windows checkout with core.autocrlf gives the CSS CRLF line endings.
const cvdCss = cvdRaw.replace(/\r\n/g, "\n");

describe("design tokens", () => {
  it.each([
    ["--qm-bg", "--qm-canvas"],
    ["--qm-surface", "--qm-panel"],
    ["--qm-surface-raised", "--qm-raised"],
  ])("keeps %s as an alias of %s", (old, next) => {
    expect(tokens).toMatch(new RegExp(String.raw`${old}\s*:\s*var\(${next}\)\s*;`));
  });

  it("base styles use the focus ring and stencil headings", () => {
    expect(base).toMatch(/:focus-visible\s*\{[^}]*box-shadow:\s*var\(--qm-focus-ring\)/);
    expect(base).toMatch(/\.qm-stencil[^{]*\{[^}]*font-family:\s*var\(--qm-font-stencil\)/);
  });

  it("base type sizes come from tokens", () => {
    expect(base).toMatch(/body\s*\{[^}]*font-size:\s*var\(--qm-text-14\)/);
    expect(base).toMatch(/\bh1\s*\{[^}]*font-size:\s*var\(--qm-text-20\)/);
    expect(base).toMatch(/\bh2\s*\{[^}]*font-size:\s*var\(--qm-text-16\)/);
  });
});

// WCAG 2.x contrast over the light-dark(light, dark) pairs in tokens.css.
type Rgb = [number, number, number];
const THEMES = ["light", "dark"] as const;
type Theme = (typeof THEMES)[number];

function hex(value: string): Rgb {
  const m = /^#([0-9a-f]{6})$/i.exec(value.trim());
  if (!m) throw new Error(`not a 6-digit hex color: ${value}`);
  return [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16)) as Rgb;
}

function pair(name: string): Record<Theme, Rgb> {
  const m = new RegExp(String.raw`${name}\s*:\s*light-dark\(\s*(#[0-9a-f]{6})\s*,\s*(#[0-9a-f]{6})\s*\)\s*;`, "i").exec(tokens);
  if (!m) throw new Error(`${name} is not a light-dark(#hex, #hex) pair`);
  return { light: hex(m[1]), dark: hex(m[2]) };
}

function single(name: string): Rgb {
  const m = new RegExp(String.raw`${name}\s*:\s*(#[0-9a-f]{6})\s*;`, "i").exec(tokens);
  if (!m) throw new Error(`${name} is not a single hex value`);
  return hex(m[1]);
}

function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map((c) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** color-mix(in srgb, tone p, base) (the Badge fill composited over its surface). */
function mix(tone: Rgb, base: Rgb, p: number): Rgb {
  return tone.map((c, i) => c * p + base[i] * (1 - p)) as Rgb;
}

const SURFACES = ["--qm-canvas", "--qm-panel", "--qm-raised", "--qm-popover"];
const TEXT_TONES = ["--qm-text-muted", "--qm-accent-text", "--qm-ok", "--qm-warn", "--qm-danger", "--qm-info"];
const cases = (names: string[], surfaces: string[]) =>
  THEMES.flatMap((theme) => names.flatMap((fg) => surfaces.map((bg) => [theme, fg, bg] as const)));

describe("token contrast", () => {
  it.each(THEMES)("%s: accent contrast text on accent is at least 4.5:1", (theme) => {
    expect(contrast(pair("--qm-accent-contrast")[theme], pair("--qm-accent")[theme])).toBeGreaterThanOrEqual(4.5);
  });

  it.each([1, 2, 3, 4, 5, 6])("separator --qm-sep-%i is at least 3:1 on the dark panel", (n) => {
    expect(contrast(single(`--qm-sep-${n}`), pair("--qm-panel").dark)).toBeGreaterThanOrEqual(3);
  });

  const ATTRS = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => `--qm-attr-${n}`);

  it.each(cases(ATTRS, ["--qm-canvas", "--qm-panel", "--qm-raised"]))("%s: mod colour %s on %s is at least 3:1", (theme, fg, bg) => {
    expect(contrast(pair(fg)[theme], pair(bg)[theme])).toBeGreaterThanOrEqual(3);
  });

  it.each(THEMES.flatMap((theme) => COLOUR_VISIONS.filter((m) => m !== "mono").map((mode) => [theme, mode] as const)))(
    "%s: mod colours stay apart with %s colour vision",
    (theme, mode: ColourVision) => {
      const seen = ATTRS.map((n) => simulate(pair(n)[theme], mode));
      const min = mode === "standard" ? 10 : 5;
      for (let i = 0; i < seen.length; i++) {
        for (let j = i + 1; j < seen.length; j++) {
          expect(deltaE2000(seen[i], seen[j]), `${ATTRS[i]} vs ${ATTRS[j]}`).toBeGreaterThanOrEqual(min);
        }
      }
    },
  );

  it("Badge fills its tone at 14% and uses accent text for the accent tone", () => {
    expect(badge).toMatch(/color-mix\(in srgb, var\(--tone\) 14%, transparent\)/);
    expect(badge).toMatch(/\.tone-accent\s*\{[^}]*--tone:\s*var\(--qm-accent-text\)/);
  });
});

// Colour vision modes (cvd.css) on top of the base tokens, with and without high contrast.
const STATUS = ["--qm-ok", "--qm-warn", "--qm-danger", "--qm-info"];

function block(selector: string): string {
  const esc = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const m = new RegExp(String.raw`${esc}\s*\{([^}]*)\}`).exec(cvdCss);
  if (!m) throw new Error(`no ${selector} block in cvd.css`);
  return m[1];
}

/** The body of the rule that lists `selector` (alone or in a comma list); null when there is none. */
function rule(css: string, selector: string): string | null {
  for (const m of css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^}]*)\}/g)) {
    if (m[1].split(",").some((s) => s.trim() === selector)) return m[2];
  }
  return null;
}

function pairIn(css: string, name: string): Record<Theme, Rgb> | null {
  const m = new RegExp(String.raw`${name}\s*:\s*light-dark\(\s*(#[0-9a-f]{6})\s*,\s*(#[0-9a-f]{6})\s*\)\s*;`, "i").exec(css);
  return m ? { light: hex(m[1]), dark: hex(m[2]) } : null;
}

/** The effective colour of `name` in a mode and theme, the way the cascade resolves it. */
function resolved(name: string, mode: ColourVision, theme: Theme, high: boolean): Rgb {
  if (high) {
    const both = mode === "standard" ? null : rule(cvdCss, `:root[data-contrast="high"][data-cvd="${mode}"]`);
    const b = both ? pairIn(both, name) : null;
    if (b) return b[theme];
    const v = pairIn(block(':root[data-contrast="high"]'), name);
    if (v) return v[theme];
  }
  if (mode !== "standard") {
    const v = pairIn(block(`[data-cvd-preview="${mode}"]`), name);
    if (v) return v[theme];
  }
  return pair(name)[theme];
}

const MODES = COLOUR_VISIONS;
const combos = MODES.flatMap((mode) => THEMES.flatMap((theme) => [false, true].map((high) => [mode, theme, high] as const)));

describe("colour vision palettes", () => {
  it.each(MODES.filter((m) => m !== "standard"))("%s overrides every status tone, for the page and for previews", (mode) => {
    const css = block(`[data-cvd-preview="${mode}"]`);
    for (const name of STATUS) expect(pairIn(css, name), name).not.toBeNull();
    expect(cvdCss).toContain(`:root[data-cvd="${mode}"],\n[data-cvd-preview="${mode}"]`);
  });

  it.each(combos)("%s, %s, high contrast %s: text and badges pass contrast on every surface", (mode, theme, high) => {
    for (const fg of [...TEXT_TONES, "--qm-text"]) {
      const tone = resolved(fg, mode, theme, high);
      for (const bg of SURFACES) {
        const surface = resolved(bg, mode, theme, high);
        expect(contrast(tone, surface), `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(tone, mix(tone, surface, 0.14)), `${fg} badge on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    }
    for (const fg of ["--qm-border-strong", "--qm-enabled"]) {
      for (const bg of SURFACES) {
        const c = contrast(resolved(fg, mode, theme, high), resolved(bg, mode, theme, high));
        expect(c, `${fg} on ${bg}`).toBeGreaterThanOrEqual(high ? 4.5 : 3);
      }
    }
    if (high) {
      for (const fg of ["--qm-text", "--qm-text-muted", "--qm-accent-text"]) {
        for (const bg of SURFACES) {
          const c = contrast(resolved(fg, mode, theme, high), resolved(bg, mode, theme, high));
          expect(c, `${fg} on ${bg}`).toBeGreaterThanOrEqual(7);
        }
      }
    }
  });

  // Standard must be clearly apart with full colour vision; each mode under its own simulation.
  const MIN_DELTA_E: Record<Exclude<ColourVision, "mono">, number> = { standard: 20, deutan: 15, protan: 15, tritan: 15 };
  it.each(
    (Object.keys(MIN_DELTA_E) as Exclude<ColourVision, "mono">[]).flatMap((mode) => THEMES.map((theme) => [mode, theme] as const)),
  )("%s, %s: status colours stay apart under the simulation", (mode, theme) => {
    const seen = STATUS.map((name) => simulate(resolved(name, mode, theme, false), mode));
    for (let i = 0; i < seen.length; i++)
      for (let j = i + 1; j < seen.length; j++)
        expect(deltaE2000(seen[i], seen[j]), `${STATUS[i]} vs ${STATUS[j]}`).toBeGreaterThanOrEqual(MIN_DELTA_E[mode]);
  });

  // The widest range text can use with 4.5:1 contrast is about 37 L* (light) and 30 L* (dark), so the
  // four greys are as far apart as that allows; the badge icons tell them apart beyond that.
  it.each([["light", 12], ["dark", 9.5]] as const)("mono, %s: status greys are at least %s L* apart", (theme, min) => {
    const l = STATUS.map((name) => lightness(simulate(resolved(name, "mono", theme, false), "mono")));
    for (let i = 0; i < l.length; i++)
      for (let j = i + 1; j < l.length; j++) expect(Math.abs(l[i] - l[j]), `${STATUS[i]} vs ${STATUS[j]}`).toBeGreaterThanOrEqual(min);
  });

  it("every status badge shows its icon next to its text", () => {
    expect(badge).toMatch(/\{#if status && icon\}<StatusIcon tone=\{status\}/);
    expect(badge).toMatch(/\{@render children\?\.\(\)\}/);
    expect(badge).toMatch(/\.tone-info\s*\{[^}]*--tone:\s*var\(--qm-info\)/);
  });
});

// The extra themes (themes.css): single colours per theme over the tones of their colour scheme.
const themesCss = themesRaw.replace(/\r\n/g, "\n");
const EXTRA_THEMES = [
  ["graphite", "dark"],
  ["black", "dark"],
  ["midnight", "dark"],
  ["paper", "light"],
  ["desert", "light"],
] as const;

function hexIn(css: string | null, name: string): Rgb | null {
  if (!css) return null;
  const m = new RegExp(String.raw`${name}\s*:\s*(#[0-9a-f]{6})\s*;`, "i").exec(css);
  return m ? hex(m[1]) : null;
}

/** The colour of `name` in an extra theme, by specificity: theme with high contrast, the high
 *  contrast and colour vision rules of :root, then the theme, then the scheme's base token. */
function themed(name: string, themeName: string, scheme: Theme, mode: ColourVision, high: boolean): Rgb {
  if (high) {
    const v = hexIn(rule(themesCss, `html[data-theme="${themeName}"][data-contrast="high"]`), name);
    if (v) return v;
  }
  if (high || mode !== "standard") {
    const base = pair(name)[scheme];
    const v = resolved(name, mode, scheme, high);
    if (v.join() !== base.join()) return v;
  }
  return hexIn(rule(themesCss, `html[data-theme="${themeName}"]`), name) ?? pair(name)[scheme];
}

describe("extra themes", () => {
  it.each(EXTRA_THEMES)("%s sets its colour scheme and every surface", (name, scheme) => {
    const css = rule(themesCss, `html[data-theme="${name}"]`);
    expect(css).toMatch(new RegExp(String.raw`color-scheme:\s*${scheme};`));
    for (const t of [...SURFACES, "--qm-border", "--qm-border-strong", "--qm-text", "--qm-text-muted"]) expect(hexIn(css, t), t).not.toBeNull();
  });

  it.each(EXTRA_THEMES.flatMap(([name, scheme]) => MODES.flatMap((mode) => [false, true].map((high) => [name, scheme, mode, high] as const))))(
    "%s (%s), %s, high contrast %s: text, badges and boundaries pass contrast",
    (name, scheme, mode, high) => {
      const c = (token: string) => themed(token, name, scheme, mode, high);
      for (const fg of [...TEXT_TONES, "--qm-text"]) {
        for (const bg of SURFACES) {
          expect(contrast(c(fg), c(bg)), `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
          expect(contrast(c(fg), mix(c(fg), c(bg), 0.14)), `${fg} badge on ${bg}`).toBeGreaterThanOrEqual(4.5);
        }
      }
      for (const fg of ["--qm-border-strong", "--qm-enabled"]) {
        for (const bg of SURFACES) expect(contrast(c(fg), c(bg)), `${fg} on ${bg}`).toBeGreaterThanOrEqual(high ? 4.5 : 3);
      }
      if (high) {
        for (const fg of ["--qm-text", "--qm-text-muted", "--qm-accent-text"]) {
          for (const bg of SURFACES) expect(contrast(c(fg), c(bg)), `${fg} on ${bg}`).toBeGreaterThanOrEqual(7);
        }
      }
      expect(contrast(c("--qm-accent-contrast"), c("--qm-accent"))).toBeGreaterThanOrEqual(4.5);
      for (let n = 1; n <= 8; n++) {
        for (const bg of ["--qm-canvas", "--qm-panel", "--qm-raised"]) expect(contrast(c(`--qm-attr-${n}`), c(bg)), `attr ${n} on ${bg}`).toBeGreaterThanOrEqual(3);
      }
    },
  );

  it("the boot script and the theme list name the same themes", async () => {
    const boot = (await import("../../public/boot.js?raw")).default as string;
    const { THEMES: LIST } = await import("../../src/lib/settings/form");
    for (const t of LIST) if (t.value !== "system") expect(boot).toMatch(new RegExp(String.raw`\b${t.value}: 1`));
    for (const [name] of EXTRA_THEMES) expect(LIST.some((t) => t.value === name)).toBe(true);
  });
});

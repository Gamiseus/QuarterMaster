/** Window widths below this get the list alone, with the mod's page over it. */
export const NARROW_MAX = 1100;
/** The mod's page: the smallest and largest width it can be dragged to. */
export const PAGE_MIN = 340;
export const PAGE_MAX = 1100;
/** The table of mods keeps at least this much. */
export const LIST_MIN = 420;

export type WidthClass = "narrow" | "medium" | "wide";

/** `scale` is the text size: large text needs a wider window for the same. */
export function widthClass(windowWidth: number, scale = 1): WidthClass {
  if (windowWidth < NARROW_MAX * scale) return "narrow";
  return windowWidth < 1600 * scale ? "medium" : "wide";
}

/** A width for the page that leaves the table its own. */
export function clampPageWidth(width: number, areaWidth: number): number {
  const most = Math.max(PAGE_MIN, Math.min(PAGE_MAX, areaWidth - LIST_MIN));
  return Math.round(Math.min(most, Math.max(PAGE_MIN, width)));
}

export function defaultPageWidth(areaWidth: number): number {
  return clampPageWidth(areaWidth * 0.4, areaWidth);
}

const key = (cls: WidthClass) => `qm.mods.page.${cls}`;

/** The width the user chose for this window class; a per-viewer convenience, so storage failures are ignored. */
export function loadSplit(cls: WidthClass): number | null {
  try {
    const raw = localStorage.getItem(key(cls));
    const n = raw === null ? Number.NaN : Number(raw);
    return Number.isFinite(n) && n > 0 ? n : null;
  } catch {
    return null;
  }
}

export function saveSplit(cls: WidthClass, width: number | null): void {
  try {
    if (width === null) localStorage.removeItem(key(cls));
    else localStorage.setItem(key(cls), String(Math.round(width)));
  } catch {
    // Private mode or blocked storage: the default is used next time.
  }
}

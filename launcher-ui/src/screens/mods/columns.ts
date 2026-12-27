/** Which columns the table of mods has room for, and their widths. */
export interface Columns {
  author: boolean;
  category: boolean;
  changes: boolean;
  css: string;
}

/** `width` is the table's, in px; `textSize` the size of its text, so large text gets fewer columns. */
export function columnsFor(width: number, textSize: number): Columns {
  const w = width / textSize;
  const c = { category: w >= 74, author: w >= 60, changes: w >= 46 };
  const parts = ["18px", "calc(var(--qm-control-box, 16px) + 4px)", "calc(var(--qm-text-13) * 2.4)", "minmax(0, 2.2fr)"];
  if (c.author) parts.push("minmax(0, 0.9fr)");
  if (c.category) parts.push("minmax(0, 0.8fr)");
  if (c.changes) parts.push("minmax(calc(var(--qm-text-13) * 6), 0.7fr)");
  parts.push(w >= 36 ? "minmax(calc(var(--qm-text-13) * 8), 0.7fr)" : "calc(var(--qm-text-13) * 5)", "calc(var(--qm-row-h) * 2)");
  return { ...c, css: parts.join(" ") };
}

import type { SaveComparison } from "../bindings";
import { i18n, t } from "../i18n.svelte";

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

/**
 * Backend timestamps are zoned (`2026-11-06T10:15:30-05:00[America/New_York]`); shown in local time.
 * Anything unparseable passes through.
 */
export function formatTimestamp(ts: string): string {
  const d = new Date(ts.replace(/\[[^\]]*\]$/, ""));
  if (Number.isNaN(d.getTime())) return ts;
  return d.toLocaleString(i18n.formatLocale(undefined), { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
}

export function signed(n: number): string {
  return n > 0 ? `+${n}` : String(n);
}

export interface MetricRow {
  label: string;
  a: number;
  b: number;
  delta: number;
}

/** The compare dialog's metric table, `b` relative to `a`. */
export function metricRows(c: SaveComparison): MetricRow[] {
  return [
    { label: t("dossier.campaign_day"), a: c.day_a, b: c.day_b, delta: c.day_delta },
    { label: t("dossier.rank"), a: c.rank_a, b: c.rank_b, delta: c.rank_delta },
    { label: t("dossier.experience"), a: c.experience_a, b: c.experience_b, delta: c.experience_delta },
    { label: t("dossier.kills"), a: c.campaign_kills_a, b: c.campaign_kills_b, delta: c.campaign_kills_delta },
    { label: t("dossier.casualties"), a: c.campaign_casualties_a, b: c.campaign_casualties_b, delta: c.campaign_casualties_delta },
    { label: t("dossier.tp"), a: c.tp_a, b: c.tp_b, delta: c.tp_delta },
    { label: t("format.classic_best_wave"), a: c.classic_max_wave_a, b: c.classic_max_wave_b, delta: c.classic_max_wave_delta },
  ];
}

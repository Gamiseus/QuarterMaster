import type { CatalogEntry } from "../bindings";
import { i18n, t } from "../i18n.svelte";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** `Live` (the Nexus row) and unparseable values pass through; dates read like `12 Oct 2026` (UTC). */
export function formatUpdated(iso: string): string {
  if (iso === "Live") return t("catalog.live");
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const locale = i18n.formatLocale("");
  if (locale) return d.toLocaleDateString(locale, { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
}

export function formatLicense(spdx: string | null): string {
  return !spdx || spdx === "NOASSERTION" ? t("catalog.no_license") : spdx;
}

/** Every topic of `entries`, unique and sorted. */
export function topicOptions(entries: Pick<CatalogEntry, "topics">[]): string[] {
  return [...new Set(entries.flatMap((e) => e.topics))].sort();
}

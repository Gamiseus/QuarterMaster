import type { CatalogEntry } from "../bindings";
import { i18n, t } from "../i18n.svelte";

/** `Live` (the Nexus row) and unparseable values pass through; dates read as they do on the other pages (UTC). */
export function formatUpdated(iso: string): string {
  if (iso === "Live") return t("catalog.live");
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString(i18n.formatLocale(undefined), { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
}

export function formatLicense(spdx: string | null): string {
  return !spdx || spdx === "NOASSERTION" ? t("catalog.no_license") : spdx;
}

/** Every topic of `entries`, unique and sorted. */
export function topicOptions(entries: Pick<CatalogEntry, "topics">[]): string[] {
  return [...new Set(entries.flatMap((e) => e.topics))].sort();
}

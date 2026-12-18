import type { SaveProfile, SaveSummary, SoldierSummary } from "../bindings";
import { i18n, qm, t } from "../i18n.svelte";

export interface DossierRow {
  label: string;
  value: string;
}

export type GameMode = "campaign" | "classic" | "trench";

export interface ModeSection {
  mode: GameMode;
  title: string;
  rows: DossierRow[];
}

export interface SoldierRow {
  name: string;
  rank: string;
  role: string;
  level: number;
  kills: number;
  /** Award icon ids (`sprites/award<N>.png`). */
  awards: number[];
  group: "Deployed" | "Reserve";
}

/** A slot with no save file yet: the backend sends a blank summary for it. */
export function isEmptySave(s: SaveSummary): boolean {
  return (
    s.day === 0 &&
    s.missions_completed === 0 &&
    s.deployed_squad.length === 0 &&
    s.reserve_soldiers.length === 0 &&
    !hasClassic(s) &&
    !hasTrench(s)
  );
}

const hasCampaign = (s: SaveSummary) =>
  s.day > 0 || s.missions_completed > 0 || s.campaign_experience > 0 || s.campaign_kills > 0;
const hasClassic = (s: SaveSummary) => s.classic_experience > 0 || s.classic_max_wave > 0 || s.classic_total_kills > 0;
const hasTrench = (s: SaveSummary) => s.trench_xp > 0 || s.trench_axis_kills > 0 || s.trench_sectors.length > 0;

const n = (v: number) => v.toLocaleString(i18n.formatLocale("en-US"));
const row = (label: string, value: string | number): DossierRow => ({ label, value: typeof value === "number" ? n(value) : value });

/**
 * One section per game mode the save has progress in (the save keeps the three apart; the
 * field-to-variable table is in qm-schema's save_parser.rs).
 */
export function modeSections(s: SaveSummary): ModeSection[] {
  const out: ModeSection[] = [];
  if (hasCampaign(s)) {
    const rows = [
      row(t("dossier.rank"), qm(s.campaign_rank_title) || String(s.campaign_rank)),
      row(t("dossier.experience"), s.campaign_experience),
      row(t("dossier.campaign_day"), s.day),
    ];
    if (s.area_of_operations) rows.push(row(t("dossier.area"), s.area_of_operations));
    if (s.german_commander && s.german_commander !== "Unknown") rows.push(row(t("dossier.german_commander"), s.german_commander));
    rows.push(
      row(t("dossier.missions"), s.missions_completed),
      row(t("dossier.win_streak"), s.win_streak),
      row(t("dossier.kills"), s.campaign_kills),
      row(t("dossier.casualties"), s.campaign_casualties),
      row(t("dossier.tp"), s.tactical_points),
      row(t("dossier.tp_spent"), s.total_tp_spent),
      row(t("dossier.command_points"), s.command_points),
      row(t("dossier.free_planes"), s.free_planes),
    );
    if (s.active_battle_conditions.length > 0) rows.push(row(t("dossier.conditions"), s.active_battle_conditions.join(", ")));
    out.push({ mode: "campaign", title: t("dossier.campaign"), rows });
  }
  if (hasClassic(s)) {
    out.push({
      mode: "classic",
      title: t("dossier.classic"),
      rows: [
        row(t("dossier.rank"), qm(s.rank_title) || String(s.classic_rank)),
        row(t("dossier.experience"), s.classic_experience),
        row(t("dossier.best_wave"), s.classic_max_wave),
        row(t("dossier.current_wave"), s.classic_current_wave),
        row(t("dossier.total_kills"), s.classic_total_kills),
        row(t("dossier.total_casualties"), s.classic_total_casualties),
      ],
    });
  }
  if (hasTrench(s)) {
    const rows = [
      row(t("dossier.rank"), qm(s.trench_rank_title) || String(s.trench_rank)),
      row(t("dossier.experience"), s.trench_xp),
      row(t("dossier.axis_kills"), s.trench_axis_kills),
      row(t("dossier.total_casualties"), s.trench_total_casualties),
      row(t("dossier.escalation"), s.trench_escalation),
    ];
    if (s.trench_sectors.length > 0) rows.push(row(t("dossier.sectors"), s.trench_sectors.join(", ")));
    if (s.reinforcement_cards.length > 0) rows.push(row(t("dossier.cards"), s.reinforcement_cards.length));
    out.push({ mode: "trench", title: t("dossier.trench"), rows });
  }
  return out;
}

/** Deployed, reserve and fallen counts, and unlocked classes. */
export function squadRows(s: SaveSummary): DossierRow[] {
  const rows = [
    row(t("dossier.deployed"), s.deployed_squad.length),
    row(t("dossier.reserves"), s.reserve_soldiers.length),
    row(t("dossier.fallen"), s.fallen_soldiers_count),
  ];
  if (s.unlocked_classes.length > 0) rows.push(row(t("dossier.unlocked"), s.unlocked_classes.join(", ")));
  return rows;
}

const soldier = (x: SoldierSummary, group: SoldierRow["group"]): SoldierRow => ({
  name: x.name,
  rank: qm(x.rank_title) || String(x.rank),
  role: qm(x.specialization),
  level: x.level,
  kills: x.kills,
  awards: x.award_icons ?? [],
  group,
});

/** A soldier row's group, as shown. */
export function groupLabel(group: SoldierRow["group"]): string {
  return group === "Deployed" ? t("dossier.group_deployed") : t("dossier.group_reserve");
}

/** Deployed soldiers, then the reserve, in save order. */
export function soldierRows(s: SaveSummary): SoldierRow[] {
  return [...s.deployed_squad.map((x) => soldier(x, "Deployed")), ...s.reserve_soldiers.map((x) => soldier(x, "Reserve"))];
}

/** A plain-text dossier for export: every mode with progress, the squad, soldiers and mods. */
export function dossierText(s: SaveSummary, profile: Pick<SaveProfile, "name" | "active_mods_fingerprint">): string {
  const lines: string[] = [t("dossier.title", { name: profile.name }), ""];
  const block = (title: string, rows: DossierRow[]) => {
    lines.push(title.toUpperCase());
    const w = Math.max(...rows.map((r) => r.label.length));
    for (const r of rows) lines.push(`  ${r.label.padEnd(w)}  ${r.value}`);
    lines.push("");
  };
  const sections = modeSections(s);
  if (sections.length === 0) lines.push(t("dossier.no_progress"), "");
  for (const sec of sections) block(sec.title, sec.rows);
  block(t("dossier.squad"), squadRows(s));
  const soldiers = soldierRows(s);
  if (soldiers.length > 0) {
    lines.push(t("dossier.soldiers").toUpperCase());
    for (const x of soldiers) {
      const who = x.role ? t("dossier.who_role", { name: x.name, rank: x.rank, role: x.role }) : t("dossier.who", { name: x.name, rank: x.rank });
      lines.push(`  ${groupLabel(x.group).padEnd(8)} ${who}: ${t("dossier.soldier_stats", { level: x.level, kills: x.kills, awards: x.awards.length })}`);
    }
    lines.push("");
  }
  if (s.ribbons.length > 0) lines.push(t("dossier.ribbons").toUpperCase(), `  ${s.ribbons.join(", ")}`, "");
  const mods = Object.entries(profile.active_mods_fingerprint ?? {}).filter((e): e is [string, string] => e[1] !== undefined);
  if (mods.length > 0) {
    lines.push(t("dossier.mods_last_used").toUpperCase());
    for (const [id, v] of mods.sort(([a], [b]) => a.localeCompare(b))) lines.push(`  ${id} ${v}`);
    lines.push("");
  }
  return lines.join("\n").trimEnd() + "\n";
}

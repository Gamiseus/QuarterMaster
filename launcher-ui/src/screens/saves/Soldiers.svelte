<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Section } from "../../components/ui";
  import type { SaveSummary } from "../../lib/bindings";
  import { groupLabel, soldierRows } from "../../lib/saves/dossier";
  import SpriteImage from "./SpriteImage.svelte";

  interface Props {
    summary: SaveSummary;
  }

  let { summary }: Props = $props();

  const rows = $derived(soldierRows(summary));
  /** Award images shown per soldier; the count covers the rest. */
  const SHOWN_AWARDS = 6;
</script>

<Section title={t("saves.slot_detail.soldiers")} flush>
{#if rows.length === 0}
  <p class="qm-muted">{t("saves.soldiers_tab.empty_text")}</p>
{:else}
  <div class="wide">
  <table class="soldiers">
    <thead>
      <tr>
        <th scope="col">{t("common.name")}</th>
        <th scope="col">{t("saves.soldiers_tab.group")}</th>
        <th scope="col">{t("saves.soldiers_tab.rank")}</th>
        <th scope="col">{t("saves.soldiers_tab.role")}</th>
        <th scope="col" class="num">{t("saves.soldiers_tab.level")}</th>
        <th scope="col" class="num">{t("saves.soldiers_tab.kills")}</th>
        <th scope="col">{t("saves.soldiers_tab.awards")}</th>
      </tr>
    </thead>
    <tbody>
      {#each rows as s, i (i)}
        <tr>
          <td>{s.name}</td>
          <td>{groupLabel(s.group)}</td>
          <td>{s.rank}</td>
          <td>{s.role}</td>
          <td class="num">{s.level}</td>
          <td class="num">{s.kills}</td>
          <td>
            <span class="awards">
              {#each s.awards.slice(0, SHOWN_AWARDS) as icon, j (j)}
                <SpriteImage kind="award" id={icon} alt={t("saves.soldiers_tab.award", { id: icon })} class="award" />
              {/each}
              <span class="qm-muted count">{s.awards.length}</span>
            </span>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
  </div>
{/if}
</Section>

<style>
  p {
    margin: 0;
    padding: var(--qm-space-3);
    font-size: var(--qm-text-13);
  }

  /* Its columns do not fold: a narrow page scrolls them. */
  .wide {
    overflow-x: auto;
  }

  .soldiers {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--qm-text-13);
  }

  th {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-weight: 400;
    text-align: left;
  }

  th,
  td {
    padding: 4px var(--qm-space-3);
  }

  tbody tr {
    border-top: 1px solid var(--qm-border);
  }

  tbody tr:hover {
    background: var(--qm-hover);
  }

  td:first-child {
    white-space: nowrap;
  }

  .num {
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .awards {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .awards :global(.award) {
    width: 16px;
    height: 16px;
  }

  .count {
    margin-left: var(--qm-space-1);
    font-size: var(--qm-text-12);
  }
</style>

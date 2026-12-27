<script lang="ts" module>
  /** A filter's name, as its button says it. */
  export const chipLabel = (chip: FilterChip): string =>
    ({ enabled: t("mods.detail_panel.enabled"), disabled: t("mods.common.state_disabled"), conflicts: t("mods.filter_bar.conflicts"), updates: t("settings.updates_card.updates") })[chip];
</script>

<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { TextField } from "../../components/ui";
  import type { FilterChip } from "../../lib/modlist/filter";

  interface Props {
    text: string;
    chips: Set<FilterChip>;
    /** How many mods each filter would show; one without any is left out. */
    counts: Record<FilterChip, number>;
  }

  let {
    text = $bindable(""),
    chips = $bindable(new Set()),
    counts,
  }: Props = $props();

  const CHIPS = $derived((["enabled", "disabled", "conflicts", "updates"] as const).filter((c) => counts[c] > 0 || chips.has(c)));

  function toggle(chip: FilterChip) {
    const next = new Set(chips);
    if (!next.delete(chip)) next.add(chip);
    chips = next;
  }

</script>

<div class="bar">
  <TextField class="search" label={t("mods.filter_bar.filter_mods")} hideLabel placeholder={t("mods.filter_bar.filter_mods")} title={t("mods.filter_bar.name_or_id")} bind:value={text} />
  <div class="chips" role="group" aria-label={t("mods.filter_bar.show_only")}>
    {#each CHIPS as chip (chip)}
      <button type="button" class="chip" aria-pressed={chips.has(chip)} onclick={() => toggle(chip)}>{chipLabel(chip)} {counts[chip]}</button>
    {/each}
  </div>
</div>

<style>
  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .bar > :global(.search) {
    flex: 1 1 11em;
    max-width: 40em;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
  }

  .chip {
    min-height: var(--qm-row-h);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: none;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
    font-variant-numeric: tabular-nums;
  }

  .chip:hover {
    background: var(--qm-hover);
    color: var(--qm-text);
  }

  .chip[aria-pressed="true"] {
    border-color: var(--qm-text);
    background: var(--qm-raised);
    color: var(--qm-text);
  }
</style>
